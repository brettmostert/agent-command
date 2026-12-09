package daemon

import (
	"cmp"
	"context"
	"strings"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/term"
)

// fanOutFrom makes a fan-out from sessions that are there already: each one
// moves into it and is sent its prompt, in its own folder. A session that
// can't take a prompt now is left out, with why, in Failed. It needs two that
// can.
func (d *Daemon) fanOutFrom(ctx context.Context, req ipc.FanOutNewRequest) (*ipc.FanOutResult, error) {
	if len(req.Runs) > 0 {
		return nil, badRequest("a fan-out is made from harnesses to run its prompt in, or from sessions, not both")
	}
	out := &ipc.FanOutResult{}
	d.mu.Lock()
	var picked []*core.Session
	seen := map[string]bool{}
	for _, id := range req.Sessions {
		if seen[id] {
			continue
		}
		seen[id] = true
		s, err := d.store.Session(ctx, id)
		if err != nil {
			out.Failed = append(out.Failed, ipc.FanOutFailure{Harness: id, Error: "no session has that id"})
			continue
		}
		if why := whyNoPrompt(s); why != "" {
			out.Failed = append(out.Failed, ipc.FanOutFailure{Harness: nameOf(s), Error: why})
			continue
		}
		picked = append(picked, s)
	}
	if len(picked) < 2 {
		d.mu.Unlock()
		return nil, invalid("a fan-out needs two or more sessions that can take a prompt%s", leftOut(out.Failed))
	}
	first := picked[0]
	parent, ws := req.GroupID, req.WorkspaceID
	if parent == "" && ws == "" {
		parent, ws = d.fanOutParent(ctx, first), first.WorkspaceID
	}
	if parent != "" {
		if err := checkParent(ctx, d.store, parent); err != nil {
			d.mu.Unlock()
			return nil, err
		}
	}
	f := core.FanOut{Prompt: req.Prompt, Dir: cmp.Or(req.Dir, first.Cwd)}
	g, err := d.createFanOut(ctx, cmp.Or(strings.TrimSpace(req.Name), fanOutName(req.Prompt)), ws, parent, f)
	if err != nil {
		d.mu.Unlock()
		return nil, err
	}
	ids := make([]string, len(picked))
	for i, s := range picked {
		ids[i] = s.ID
		f.Runs = append(f.Runs, core.FanOutRun{SessionID: s.ID, HarnessID: s.HarnessID, HarnessKind: s.HarnessKind})
	}
	err = d.store.MoveIntoFanOut(ctx, g.ID, ids...)
	if err == nil {
		err = d.store.SetFanOut(ctx, g.ID, f)
	}
	if err == nil {
		err = pruneFanOuts(ctx, d.store) // the fan-outs they left
	}
	if err != nil {
		_ = d.store.DeleteGroup(ctx, g.ID)
	}
	d.mu.Unlock()
	if err != nil {
		return nil, err
	}
	g.FanOut = &f
	out.Group = ipc.GroupOf(g)
	for _, s := range picked {
		if err := d.sendFanOutPrompt(ctx, s, req.Prompt); err != nil {
			out.Failed = append(out.Failed, ipc.FanOutFailure{Harness: nameOf(s), Error: "it's in the fan-out, but its prompt wasn't sent: " + err.Error()})
		}
		d.mu.Lock()
		if now, err := d.store.Session(ctx, s.ID); err == nil {
			s = now
		}
		d.mu.Unlock()
		out.Sessions = append(out.Sessions, ipc.SessionOf(s))
	}
	return out, nil
}

// whyNoPrompt is why session s can't take a fan-out's prompt now ("" when it
// can): it must be an agent acmd runs here, done with its turn or stopped.
func whyNoPrompt(s *core.Session) string {
	switch {
	case s.Status == core.StatusArchived:
		return "it's archived"
	case s.IsTerminal():
		return "it's a terminal"
	case s.OnHost():
		return "it runs on " + s.Host
	case s.Kind != core.KindHosted:
		return "acmd didn't start it, so it can't send it a prompt"
	}
	switch s.Status {
	case core.StatusDone, core.StatusError, core.StatusPaused, core.StatusFinished:
		return ""
	case core.StatusBusy:
		return "it's busy"
	case core.StatusWaiting:
		return "it's waiting for you"
	case core.StatusStarting:
		return "it hasn't started yet"
	}
	return "it can't take a prompt now"
}

// leftOut says which sessions were left out of a fan-out, and why.
func leftOut(failed []ipc.FanOutFailure) string {
	if len(failed) == 0 {
		return ""
	}
	parts := make([]string, len(failed))
	for i, f := range failed {
		parts[i] = f.Harness + ": " + f.Error
	}
	return " (" + strings.Join(parts, "; ") + ")"
}

// fanOutParent is the group a fan-out made from s goes in: s's own, or the
// top-level group above it when that can't hold one (d.mu is held).
func (d *Daemon) fanOutParent(ctx context.Context, s *core.Session) string {
	if s.GroupID == "" {
		return ""
	}
	g, err := d.store.Group(ctx, s.GroupID)
	switch {
	case err != nil, g.IsSchedule():
		return ""
	case g.IsFanOut(), g.ParentID != "":
		return g.ParentID
	}
	return g.ID
}

// sendFanOutPrompt sends prompt to session s: typed in when it's done with its
// turn, or as it resumes when it's stopped.
func (d *Daemon) sendFanOutPrompt(ctx context.Context, s *core.Session, prompt string) error {
	if s.Stopped() && !term.Running(d.cfg.Paths.HostSocket(s.ID)) {
		_, err := d.resumeHosted(ctx, s, prompt, nil)
		return err
	}
	return d.typeKeys(s.ID, promptKeys(prompt))
}
