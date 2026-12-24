package daemon

import (
	"cmp"
	"context"
	"errors"
	"time"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/store"
	"github.com/brettmostert/agent-command/internal/term"
)

// frontOnce asks each running terminal what's in front, the fallback for an
// agent whose hooks are missing: an agent with no
// hooks shows unknown, and the shell back in front ends whatever agent the row
// showed. The hosts are asked without d.mu held. It reports whether anything changed.
func (d *Daemon) frontOnce(ctx context.Context) (bool, error) {
	d.mu.Lock()
	sessions, err := d.store.Sessions(ctx, false)
	d.mu.Unlock()
	if err != nil {
		return false, err
	}
	fronts := map[string]term.Front{}
	for _, s := range sessions {
		if s.IsTerminal() && s.Kind == core.KindHosted && !s.OnHost() && !s.Stopped() && s.Status != core.StatusArchived {
			if f, ok := d.cfg.HostFront(s.ID); ok {
				fronts[s.ID] = f
			}
		}
	}

	d.mu.Lock()
	defer d.mu.Unlock()
	now := d.cfg.Now()
	since := d.agentSince
	d.agentSince = map[string]time.Time{}
	changed := false
	for id, f := range fronts {
		e := core.Event{Kind: core.EventForeground, Front: f.Name, Time: now}
		if used, err := d.noteUsed(ctx, id, f); err != nil {
			return changed, err
		} else if used {
			changed = true
		}
		switch {
		case f.Shell:
			e.Front = core.FrontShell
		case core.IsAgent(f.Name):
			first, ok := since[id]
			if !ok {
				first = now
			}
			d.agentSince[id] = first
			if now.Sub(first) < cmp.Or(d.cfg.UnknownAfter, 5*time.Second) { // Claude's SessionStart comes within a second or two
				continue
			}
		default:
			continue
		}
		s, err := d.store.Session(ctx, id) // fresh: a hook may have come meanwhile
		if errors.Is(err, store.ErrNotFound) {
			continue
		}
		if err != nil {
			return changed, err
		}
		tr := core.Apply(s, e)
		if !tr.Changed() {
			continue
		}
		err = d.store.WithTx(ctx, func(st *store.Store) error {
			if err := applyInbox(ctx, st, s, e); err != nil {
				return err
			}
			if err := st.UpdateSession(ctx, s); err != nil {
				return err
			}
			return st.AppendEvent(ctx, store.LoggedEvent{SessionID: s.ID,
				Kind: string(core.EventForeground), Detail: string(s.Status) + " " + e.Front})
		})
		if err != nil {
			return changed, err
		}
		changed = true
		d.transition(s, tr)
	}
	return changed, nil
}

// usedStep is how far a terminal's last activity moves at a time, so one in use
// isn't saved, and sent to every client, on each tick.
const usedStep = time.Minute

// noteUsed makes a terminal's last activity when it was last used. An agent in
// it reports its own, and its events must not look older than the terminal's.
// Call with mu held.
func (d *Daemon) noteUsed(ctx context.Context, id string, f term.Front) (bool, error) {
	if f.Active.IsZero() || core.IsAgent(f.Name) {
		return false, nil
	}
	s, err := d.store.Session(ctx, id)
	if errors.Is(err, store.ErrNotFound) {
		return false, nil
	}
	if err != nil {
		return false, err
	}
	if s.Status != core.StatusRunning || f.Active.Sub(s.LastEventAt) < usedStep {
		return false, nil
	}
	s.LastEventAt = f.Active
	return true, d.store.UpdateSession(ctx, s)
}
