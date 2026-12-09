package daemon

import (
	"context"
	"errors"
	"time"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/store"
)

// Clearing the archive (archive.clear_after): sessions archived that long
// ago are purged, as a purge does, and archived groups and workspaces that
// old with nothing left in them are deleted. An agent's conversation is kept. Each host clears only its
// own archive.

// clearEvery is how often the archive is cleared.
const clearEvery = time.Hour

// keepClearing clears the archive now and every clearEvery.
func (d *Daemon) keepClearing(ctx context.Context) {
	d.clearArchive(ctx)
	t := time.NewTicker(clearEvery)
	defer t.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-d.stop:
			return
		case <-t.C:
			d.clearArchive(ctx)
		}
	}
}

// clearArchive purges what's been archived longer than archive.clear_after,
// unless that's 0, and says how many sessions and groups it deleted.
func (d *Daemon) clearArchive(ctx context.Context) (sessions, groups int) {
	after := d.config().Archive.ClearAfterDuration()
	if after <= 0 {
		return 0, 0
	}
	cutoff := d.cfg.Now().Add(-after)
	d.mu.Lock()
	sessions, groups, err := d.clearBefore(ctx, cutoff)
	d.mu.Unlock()
	if err != nil {
		d.cfg.Log.Printf("archive: %v", err)
	}
	if sessions+groups > 0 {
		d.cfg.Log.Printf("archive: cleared %d session(s) and %d group(s) archived before %s",
			sessions, groups, cutoff.Format(time.RFC3339))
		d.changes.bump()
	}
	return sessions, groups
}

// clearBefore purges this machine's sessions archived before cutoff, with
// archived groups they leave empty, then deletes its archived groups from
// before cutoff that are empty (d.mu is held).
func (d *Daemon) clearBefore(ctx context.Context, cutoff time.Time) (sessions, groups int, err error) {
	all, err := d.store.Sessions(ctx, true)
	if err != nil {
		return 0, 0, err
	}
	for _, s := range all {
		if s.Host != "" || s.Status != core.StatusArchived || s.ArchivedAt.After(cutoff) {
			continue
		}
		if err := d.store.DeleteSession(ctx, s.ID); err != nil {
			return sessions, groups, err
		}
		d.forget(s.ID)
		d.dropWorktree(ctx, s)
		if err := pruneGroup(ctx, d.store, s.GroupID); err != nil {
			return sessions, groups, err
		}
		sessions++
		n, err := d.dropIfEmpty(ctx, s.GroupID) // its group goes with its last session
		groups += n
		if err != nil {
			return sessions, groups, err
		}
	}
	gs, err := d.store.Groups(ctx, true)
	if err != nil {
		return sessions, groups, err
	}
	// The groups inside others first, so their parents may be empty after.
	for _, inner := range []bool{true, false} {
		for _, g := range gs {
			if (g.ParentID != "") != inner || g.ArchivedAt.IsZero() || g.ArchivedAt.After(cutoff) {
				continue
			}
			n, err := d.dropIfEmpty(ctx, g.ID)
			groups += n
			if err != nil {
				return sessions, groups, err
			}
		}
	}
	// Then the workspaces archived that long ago with nothing left in them.
	ws, err := d.store.Workspaces(ctx, true)
	if err != nil {
		return sessions, groups, err
	}
	for _, w := range ws {
		if w.ArchivedAt.IsZero() || w.ArchivedAt.After(cutoff) {
			continue
		}
		if _, err := d.dropWorkspaceIfEmpty(ctx, d.store, w.ID); err != nil {
			return sessions, groups, err
		}
	}
	return sessions, groups, nil
}

// dropIfEmpty deletes group id if it's archived and nothing is in it, then
// its parent the same way, then their workspace the same way. It says how
// many groups it deleted (d.mu is held).
func (d *Daemon) dropIfEmpty(ctx context.Context, id string) (int, error) {
	n := 0
	ws := ""
	defer func() {
		if ws != "" {
			_, _ = d.dropWorkspaceIfEmpty(ctx, d.store, ws)
		}
	}()
	for id != "" {
		g, err := d.store.Group(ctx, id)
		if errors.Is(err, store.ErrNotFound) {
			return n, nil
		}
		if err != nil {
			return n, err
		}
		if g.ArchivedAt.IsZero() {
			return n, nil
		}
		empty, err := d.store.GroupIsEmpty(ctx, id)
		if err != nil || !empty {
			return n, err
		}
		if err := d.store.DeleteGroup(ctx, id); err != nil {
			return n, err
		}
		n++
		id, ws = g.ParentID, g.WorkspaceID
	}
	return n, nil
}
