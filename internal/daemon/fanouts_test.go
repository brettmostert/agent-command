package daemon

import (
	"context"
	"testing"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
)

// fanOutWith makes a fan-out inside group parent, with a session for each
// harness kind, as the fan-out ops will.
func fanOutWith(t *testing.T, d *Daemon, parent string, kinds ...string) (*core.Group, []*core.Session) {
	t.Helper()
	ctx := context.Background()
	g, err := d.store.CreateFanOut(ctx, "fix login", "", "", parent, core.FanOut{Prompt: "Fix the login bug", Dir: t.TempDir()})
	must(t, err)
	var sessions []*core.Session
	f := *g.FanOut
	for _, kind := range kinds {
		s, err := d.newSession(ctx, ipc.NewRequest{Cwd: f.Dir, HarnessKind: kind, GroupID: g.ID, FanOut: g.ID})
		must(t, err)
		if s.GroupID != g.ID {
			t.Fatalf("a fan-out's own session went to %q", s.GroupID)
		}
		sessions = append(sessions, s)
		f.Runs = append(f.Runs, core.FanOutRun{SessionID: s.ID, HarnessKind: kind})
	}
	must(t, d.store.SetFanOut(ctx, g.ID, f))
	g, err = d.store.Group(ctx, g.ID)
	must(t, err)
	return g, sessions
}

func fanOutRuns(t *testing.T, d *Daemon, id string) []string {
	t.Helper()
	g, err := d.store.Group(context.Background(), id)
	must(t, err)
	var ids []string
	for _, r := range g.FanOut.Runs {
		ids = append(ids, r.SessionID)
	}
	return ids
}

// A fan-out keeps its prompt and its sessions' runs, and goes on the wire
// with them.
func TestAFanOutKeepsItsPromptAndRuns(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	api, err := d.store.CreateGroup(ctx, "", "API", "blue")
	must(t, err)
	g, sessions := fanOutWith(t, d, api.ID, core.HarnessClaude, core.HarnessTerminal)
	if !g.IsFanOut() || g.ParentID != api.ID || g.FanOut.Prompt != "Fix the login bug" || len(g.FanOut.Runs) != 2 || g.KindMark() != "⋔" {
		t.Fatalf("fan-out %+v %+v", g, g.FanOut)
	}
	w := ipc.GroupOf(g)
	if w.FanOut == nil || w.FanOut.Runs[0].SessionID != sessions[0].ID || !w.Core().IsFanOut() {
		t.Errorf("on the wire: %+v", w.FanOut)
	}
	// Its name is unique among the workspace's groups, as any group's is.
	if _, err := d.store.CreateFanOut(ctx, "Fix Login", "", "", "", core.FanOut{Prompt: "again"}); err == nil {
		t.Error("a second fan-out took the same name")
	}
}

// Nothing moves into a fan-out; a session moved out leaves it for good.
func TestNothingMovesIntoAFanOut(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	g, sessions := fanOutWith(t, d, "", core.HarnessClaude, core.HarnessTerminal)
	other, err := d.newSession(ctx, ipc.NewRequest{Cwd: t.TempDir(), HarnessKind: core.HarnessTerminal})
	must(t, err)

	_, err = d.mutate(ctx, ipc.Mutation{Kind: ipc.MutMove, LocalIDs: []string{other.ID}, GroupID: g.ID})
	wantRefused(t, "moving into a fan-out", err, "only running its prompt in another harness")
	err = d.mutateOne(ctx, ipc.Mutation{Kind: ipc.MutMove, LocalID: other.ID, GroupID: g.ID})
	wantRefused(t, "moving one into a fan-out", err, "is a fan-out")

	// Out: it leaves, and its run goes.
	_, err = d.mutate(ctx, ipc.Mutation{Kind: ipc.MutMove, LocalIDs: []string{sessions[0].ID}})
	must(t, err)
	if runs := fanOutRuns(t, d, g.ID); len(runs) != 1 || runs[0] != sessions[1].ID {
		t.Errorf("runs after moving one out: %v", runs)
	}
	// And it can't go back.
	_, err = d.mutate(ctx, ipc.Mutation{Kind: ipc.MutMove, LocalIDs: []string{sessions[0].ID}, GroupID: g.ID})
	wantRefused(t, "moving back in", err, "is a fan-out")
	// One at a time, too.
	must(t, d.mutateOne(ctx, ipc.Mutation{Kind: ipc.MutMove, LocalID: sessions[1].ID}))
	if runs := fanOutRuns(t, d, g.ID); len(runs) != 0 {
		t.Errorf("runs after moving the last out: %v", runs)
	}
}

// A set made with a session elsewhere takes the fan-out's session out of it.
func TestASetElsewhereTakesASessionOutOfItsFanOut(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	g, sessions := fanOutWith(t, d, "", core.HarnessTerminal, core.HarnessTerminal)
	// A set of its own sessions keeps them in it.
	_, err := d.mutate(ctx, ipc.Mutation{Kind: ipc.MutSetCreate, SetID: "set1", LocalIDs: []string{sessions[0].ID, sessions[1].ID}})
	must(t, err)
	if runs := fanOutRuns(t, d, g.ID); len(runs) != 2 {
		t.Errorf("a set of its own sessions: runs %v", runs)
	}
	_, err = d.mutate(ctx, ipc.Mutation{Kind: ipc.MutSetEnd, SetID: "set1"})
	must(t, err)
	other, err := d.newSession(ctx, ipc.NewRequest{Cwd: t.TempDir(), HarnessKind: core.HarnessTerminal})
	must(t, err)
	_, err = d.mutate(ctx, ipc.Mutation{Kind: ipc.MutSetCreate, SetID: "set2", LocalIDs: []string{other.ID, sessions[0].ID}})
	must(t, err)
	if runs := fanOutRuns(t, d, g.ID); len(runs) != 1 || runs[0] != sessions[1].ID {
		t.Errorf("after a set elsewhere: runs %v", runs)
	}
}

// A session started in a fan-out by anything but its ops, such as ⌘N with
// it selected or a child of one of its sessions, goes where it sits.
func TestANewSessionInAFanOutGoesWhereItSits(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	api, err := d.store.CreateGroup(ctx, "", "API", "blue")
	must(t, err)
	g, sessions := fanOutWith(t, d, api.ID, core.HarnessTerminal)
	s, err := d.newSession(ctx, ipc.NewRequest{Cwd: t.TempDir(), HarnessKind: core.HarnessTerminal, GroupID: g.ID})
	must(t, err)
	child, err := d.newSession(ctx, ipc.NewRequest{Cwd: t.TempDir(), HarnessKind: core.HarnessTerminal, Parent: sessions[0].ID})
	must(t, err)
	if s.GroupID != api.ID || child.GroupID != api.ID || child.ParentSession != sessions[0].ID {
		t.Errorf("started in the fan-out: %q; its session's child: %q", s.GroupID, child.GroupID)
	}
	if runs := fanOutRuns(t, d, g.ID); len(runs) != 1 {
		t.Errorf("runs %v", runs)
	}
}

// A fan-out holds no groups, has no path, and holds no job's schedule group.
func TestAFanOutHoldsOnlyItsSessions(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	g, _ := fanOutWith(t, d, "")
	plain, err := d.store.CreateGroup(ctx, "", "Docs", "green")
	must(t, err)
	_, err = d.mutate(ctx, ipc.Mutation{Kind: ipc.MutGroupNest, GroupID: plain.ID, ParentID: g.ID})
	wantRefused(t, "nesting in a fan-out", err, "it holds only its sessions")
	_, err = d.mutate(ctx, ipc.Mutation{Kind: ipc.MutGroupPath, GroupID: g.ID, Path: t.TempDir()})
	wantRefused(t, "a path for a fan-out", err, "its sessions start in its own folder")
	j := folderJob(t.TempDir())
	j.GroupID = g.ID
	if _, err := d.saveJob(ctx, j); err == nil {
		t.Error("a job's schedule group went in a fan-out")
	}
	// It can go inside a top-level group, like any group.
	_, err = d.mutate(ctx, ipc.Mutation{Kind: ipc.MutGroupNest, GroupID: g.ID, ParentID: plain.ID})
	must(t, err)
}

// Deleting a fan-out's session drops its run.
func TestDeletingAFanOutsSessionDropsItsRun(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	g, sessions := fanOutWith(t, d, "", core.HarnessTerminal, core.HarnessTerminal)
	for _, s := range sessions {
		s.Status = core.StatusArchived
		must(t, d.store.UpdateSession(ctx, s))
	}
	_, err := d.mutate(ctx, ipc.Mutation{Kind: ipc.MutPurge, LocalID: sessions[0].ID})
	must(t, err)
	if runs := fanOutRuns(t, d, g.ID); len(runs) != 1 || runs[0] != sessions[1].ID {
		t.Errorf("after deleting one: runs %v", runs)
	}
}
