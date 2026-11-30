package daemon

import (
	"context"
	"errors"
	"time"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/store"
)

// Schedule groups: each scheduled job has a group of its own, its schedule
// group, which holds only its runs. Its name is the job's and it sits where
// the job's Group says: at the top, or inside a top-level group or folder.
// Nothing moves in or out of it; a run leaves it by being archived.

// errScheduleGroup is why nothing moves into or out of a schedule group.
func errScheduleGroup(g *core.Group) error {
	return invalid("%q is a schedule group: it holds only its job's runs, and they leave it only by being archived", g.Name)
}

// scheduleGroup is job j's schedule group, made if it's gone, brought back if
// it's archived, and named after the job, inside parent. A parent that can't
// hold it (gone, archived, or not at the top) puts it at the top. d.mu is held.
func (d *Daemon) scheduleGroup(ctx context.Context, st *store.Store, j *core.Job, parent string) (*core.Group, error) {
	var color string
	if parent != "" {
		p, err := st.Group(ctx, parent)
		if err != nil || !p.ArchivedAt.IsZero() || p.ParentID != "" || p.IsSchedule() {
			parent = ""
		} else {
			color = p.Color
		}
	}
	g, err := st.JobGroup(ctx, j.ID)
	if errors.Is(err, store.ErrNotFound) {
		return st.CreateScheduleGroup(ctx, j.ID, j.Name, color, parent)
	}
	if err != nil {
		return nil, err
	}
	if !g.ArchivedAt.IsZero() {
		if err := st.SetGroupArchived(ctx, g.ID, false); err != nil {
			return nil, err
		}
		g.ArchivedAt = time.Time{}
	}
	if g.Name != j.Name {
		if err := st.RenameGroup(ctx, g.ID, j.Name); err != nil {
			return nil, err
		}
		g.Name = j.Name
	}
	if g.ParentID != parent {
		key := lastKey(ctx, st, parent) + 10
		if err := st.SetGroupParent(ctx, g.ID, parent, key); err != nil {
			return nil, err
		}
		g.ParentID, g.SortKey = parent, key
	}
	return g, nil
}

// deleteJob deletes a job, and archives its schedule group and every run in
// it. The group stays archived, as a plain group: no job feeds it now.
// d.mu is held.
func (d *Daemon) deleteJob(ctx context.Context, id string) error {
	if _, err := d.store.Job(ctx, id); err != nil {
		return err
	}
	g, err := d.store.JobGroup(ctx, id)
	switch {
	case errors.Is(err, store.ErrNotFound):
	case err != nil:
		return err
	default:
		if err := d.withGroupArchived(ctx, g.ID, func(st *store.Store, _ []string) error {
			if err := st.SetGroupArchived(ctx, g.ID, true); err != nil {
				return err
			}
			if err := st.ReleaseJobGroup(ctx, id); err != nil {
				return err
			}
			return st.DeleteJob(ctx, id)
		}); err != nil {
			return err
		}
		return nil
	}
	return d.store.DeleteJob(ctx, id)
}

// scheduleOf is group id when it's a schedule group, else nil.
func scheduleOf(ctx context.Context, st *store.Store, id string) *core.Group {
	if id == "" {
		return nil
	}
	g, err := st.Group(ctx, id)
	if err != nil || !g.IsSchedule() {
		return nil
	}
	return g
}

// checkMove says whether sessions can go from group from to group to:
// neither may be a schedule group, unless it's the same one.
func checkMove(ctx context.Context, st *store.Store, from, to string) error {
	if from == to {
		return nil
	}
	for _, id := range []string{to, from} {
		if g := scheduleOf(ctx, st, id); g != nil {
			return errScheduleGroup(g)
		}
	}
	return nil
}

// checkSessionsMove checks moving sessions ids to group to.
func checkSessionsMove(ctx context.Context, st *store.Store, to string, ids []string) error {
	if g := scheduleOf(ctx, st, to); g != nil {
		return errScheduleGroup(g)
	}
	for _, id := range ids {
		s, err := st.Session(ctx, id)
		if err != nil {
			continue // the move says it's gone
		}
		if err := checkMove(ctx, st, s.GroupID, to); err != nil {
			return err
		}
	}
	return nil
}

// refuseSchedule refuses what can't be done to a schedule group, saying what to do instead.
func refuseSchedule(ctx context.Context, st *store.Store, id, what string) error {
	if g := scheduleOf(ctx, st, id); g != nil {
		return invalid("%q is a schedule group: %s", g.Name, what)
	}
	return nil
}

// autoArchive archives a job's run that just finished without needing you,
// when its job says to, and says whether it did. A run finished without you
// when its session reaches done, with no background work left, and was never
// waiting, in error or interrupted. d.mu is held.
func (d *Daemon) autoArchive(s *core.Session, tr core.Transition) bool {
	if !tr.Changed() || tr.To != core.StatusDone || s.JobID == "" || s.Host != "" || len(d.work().running[s.ID]) > 0 {
		return false
	}
	ctx := context.Background()
	j, err := d.store.Job(ctx, s.JobID)
	if err != nil || !j.AutoArchive {
		return false
	}
	if g := scheduleOf(ctx, d.store, s.GroupID); g == nil || g.JobID != j.ID {
		return false
	}
	if needed, err := d.store.NeededYou(ctx, s.ID); err != nil || needed {
		return false
	}
	if err := d.archive(ctx, s.ID); err != nil {
		d.cfg.Log.Printf("job %s: archiving its run %s: %v", j.ID, s.ID, err)
		return false
	}
	if err := d.store.NoteRunArchived(ctx, s.ID); err != nil {
		d.cfg.Log.Printf("job %s: noting its run %s was archived: %v", j.ID, s.ID, err)
	}
	return true
}
