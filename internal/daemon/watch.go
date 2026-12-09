package daemon

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"sync"
	"time"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/store"
)

const maxWait = 30 * time.Second

// changes is a revision counter clients can wait on.
type changes struct {
	mu  sync.Mutex
	rev uint64
	ch  chan struct{}
}

func (c *changes) bump() {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.rev++
	if c.ch != nil {
		close(c.ch)
	}
	c.ch = make(chan struct{})
}

func (c *changes) current() (uint64, <-chan struct{}) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.ch == nil {
		c.ch = make(chan struct{})
	}
	return c.rev, c.ch
}

func (d *Daemon) watch(ctx context.Context, req ipc.WatchRequest) (ipc.WatchResponse, error) {
	wait := time.Duration(req.WaitMS) * time.Millisecond
	if wait > maxWait {
		wait = maxWait
	}
	rev, ch := d.changes.current()
	if rev == req.Rev && wait > 0 {
		t := time.NewTimer(wait)
		select {
		case <-ch:
		case <-t.C:
		case <-ctx.Done():
		case <-d.stop:
		}
		t.Stop()
		rev, _ = d.changes.current()
	}
	return ipc.WatchResponse{Rev: rev}, nil
}

// newSession starts a hosted session.
func (d *Daemon) newSession(ctx context.Context, req ipc.NewRequest) (*core.Session, error) {
	if d.cfg.Hosts == nil {
		return nil, fmt.Errorf("sessions can't start here: run `acmd doctor`")
	}
	var (
		s   *core.Session
		err error
	)
	if req.Parent != "" {
		if err := d.childOf(ctx, &req); err != nil {
			return nil, err
		}
	}
	if req.GroupID == "" && req.WorkspaceID != "" {
		d.mu.Lock()
		_, err := liveWorkspace(ctx, d.store, req.WorkspaceID)
		d.mu.Unlock()
		if err != nil {
			return nil, err
		}
	}
	if req.Cwd == "" && req.Resume == "" {
		req.Cwd = d.folderPath(ctx, req.GroupID) // a folder's: it starts there
		if req.Cwd == "" {                       // else its workspace's, made if it's gone
			if path := d.workspacePath(ctx, d.workspaceOfGroup(ctx, req.GroupID, req.WorkspaceID)); path != "" {
				if req.Cwd, err = makeFolder(path); err != nil {
					return nil, err
				}
			}
		}
	}
	switch {
	case req.Resume != "":
		s, err = d.resumeAgentSession(ctx, req)
	case req.Cwd == "":
		return nil, badRequest("no folder for the new session")
	default:
		s, err = d.hostSession(ctx, req)
	}
	if err != nil {
		return nil, err
	}
	return d.joinSet(ctx, s, req.SetWith), nil
}

// childOf checks a new session's parent, which must be a session on this
// machine, and puts the new one in its parent's group or workspace when
// it's given neither. hostSession moves it out of a schedule group.
func (d *Daemon) childOf(ctx context.Context, req *ipc.NewRequest) error {
	d.mu.Lock()
	p, err := d.store.Session(ctx, req.Parent)
	d.mu.Unlock()
	switch {
	case errors.Is(err, store.ErrNotFound):
		return badRequest("there's no session %s to be its parent", req.Parent)
	case err != nil:
		return err
	case p.OnHost():
		return badRequest("session %s runs on %s: a new session's parent must be on the machine it starts on", req.Parent, p.Host)
	}
	if req.GroupID == "" && req.WorkspaceID == "" && p.Status != core.StatusArchived {
		req.GroupID, req.WorkspaceID = p.GroupID, p.WorkspaceID
	}
	return nil
}

// resume starts a stopped session again in a new host, continuing its
// conversation (`claude --resume`). A running one is left as it is.
func (d *Daemon) resume(ctx context.Context, id string) (*core.Session, error) {
	d.mu.Lock()
	s, err := d.store.Session(ctx, id)
	d.mu.Unlock()
	if err == nil && s.OnHost() {
		if !s.Stopped() && s.Status != core.StatusArchived {
			return s, nil // its host runs it
		}
		return nil, fmt.Errorf("this session runs on %s: resume it there", s.Host)
	}
	if d.cfg.Hosts == nil {
		return nil, errors.New("acmd can't start sessions: run `acmd doctor`")
	}
	if err != nil {
		return nil, err
	}
	switch {
	case s.Status == core.StatusArchived:
		return nil, errors.New("that session is archived (acmd unarchive first)")
	case s.ClaudeSessionID == "" && !s.IsTerminal() && !s.IsAntigravity(): // such an agy starts afresh
		return nil, errors.New("that session has no Claude conversation to resume")
	case !s.Stopped():
		return s, nil // already running
	}
	return d.resumeHosted(ctx, s, "", nil)
}

// eventTime is the time for an event acmd itself applies to s: now, but
// never before s's last event, which the state machine would drop as stale
// (hook timestamps come from other processes).
func (d *Daemon) eventTime(s *core.Session) time.Time {
	if now := d.cfg.Now(); !now.Before(s.LastEventAt) {
		return now
	}
	return s.LastEventAt
}

func decode[T any](raw json.RawMessage) (T, error) {
	var v T
	if err := json.Unmarshal(raw, &v); err != nil {
		return v, badRequest("bad request: %v", err)
	}
	return v, nil
}
