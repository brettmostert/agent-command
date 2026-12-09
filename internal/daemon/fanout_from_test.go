package daemon

import (
	"context"
	"slices"
	"strings"
	"testing"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
)

// A fan-out made from sessions that are there already moves them into it,
// nested in the first one's group, and sends each the prompt in its own
// folder: typed into one that's done, given to one that's stopped as it
// resumes. One that can't take a prompt now is left out, and says why.
func TestAFanOutFromSessionsSendsThemThePrompt(t *testing.T) {
	d, fh, _, keys := jobDaemon(t)
	ctx := context.Background()
	top, err := d.store.CreateGroup(ctx, "", "work", "")
	must(t, err)
	dirA, dirB := t.TempDir(), t.TempDir()
	newOne := func(kind, dir string, status core.Status) *core.Session {
		t.Helper()
		s, err := d.newSession(ctx, ipc.NewRequest{Cwd: dir, HarnessKind: kind, GroupID: top.ID})
		must(t, err)
		s.Status = status
		must(t, d.store.UpdateSession(ctx, s))
		return s
	}
	done := newOne(core.HarnessClaude, dirA, core.StatusDone)
	busy := newOne(core.HarnessClaude, dirA, core.StatusBusy)
	shell := newOne(core.HarnessTerminal, dirA, core.StatusRunning)
	// Stopped, with no host: it resumes with the prompt.
	stopped := &core.Session{Kind: core.KindHosted, Cwd: dirB, HarnessKind: core.HarnessAntigravity, Status: core.StatusPaused, GroupID: top.ID}
	must(t, d.store.CreateSession(ctx, stopped))

	out, err := d.fanOutNew(ctx, ipc.FanOutNewRequest{Prompt: "Fix the login bug", Sessions: []string{done.ID, busy.ID, shell.ID, stopped.ID}})
	must(t, err)
	g := out.Group
	if g.Kind != core.GroupFanOut || g.Name != "Fix the login bug" || g.Parent != top.ID || g.FanOut.Dir != dirA || g.FanOut.Worktree {
		t.Fatalf("fan-out %+v %+v", g, g.FanOut)
	}
	if len(g.FanOut.Runs) != 2 || g.FanOut.Runs[0].SessionID != done.ID || g.FanOut.Runs[1].SessionID != stopped.ID ||
		g.FanOut.Runs[1].HarnessKind != core.HarnessAntigravity {
		t.Errorf("runs %+v", g.FanOut.Runs)
	}
	if len(out.Sessions) != 2 || out.Sessions[0].ID != done.ID || out.Sessions[1].ID != stopped.ID {
		t.Fatalf("sessions %+v", out.Sessions)
	}
	var why []string
	for _, f := range out.Failed {
		why = append(why, f.Error)
	}
	if !slices.Equal(why, []string{"it's busy", "it's a terminal"}) {
		t.Errorf("left out: %+v", out.Failed)
	}
	for _, id := range []string{done.ID, stopped.ID} {
		if s, err := d.store.Session(ctx, id); err != nil || s.GroupID != g.ID {
			t.Errorf("%s isn't in the fan-out: %+v %v", id, s, err)
		}
	}
	if s, _ := d.store.Session(ctx, busy.ID); s.GroupID != top.ID {
		t.Errorf("a session left out moved: %+v", s)
	}
	if got := strings.Join(keys.keys[done.ID], "|"); got != "\x1b[200~Fix the login bug\x1b[201~|\r" {
		t.Errorf("typed into the done session %q", got)
	}
	reqs := fh.requests()
	last := reqs[len(reqs)-1]
	if last.ID != stopped.ID || last.Prompt != "Fix the login bug" || last.Dir != dirB {
		t.Errorf("the stopped session's host: %+v", last)
	}
}

// A fan-out needs two sessions that can take its prompt, and is made from
// sessions or from harnesses, not both.
func TestAFanOutFromSessionsNeedsTwo(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	dir := t.TempDir()
	s, err := d.newSession(ctx, ipc.NewRequest{Cwd: dir, HarnessKind: core.HarnessClaude})
	must(t, err)
	s.Status = core.StatusDone
	must(t, d.store.UpdateSession(ctx, s))
	_, err = d.fanOutNew(ctx, ipc.FanOutNewRequest{Prompt: "go", Sessions: []string{s.ID, "nope"}})
	if err == nil || !strings.Contains(err.Error(), "two or more") || !strings.Contains(err.Error(), "nope: no session has that id") {
		t.Errorf("one session: %v", err)
	}
	_, err = d.fanOutNew(ctx, ipc.FanOutNewRequest{Prompt: "go", Sessions: []string{s.ID}, Runs: []ipc.FanOutRun{run(core.HarnessClaude)}})
	if err == nil || !strings.Contains(err.Error(), "not both") {
		t.Errorf("sessions and runs: %v", err)
	}
	if gs, _ := d.store.Groups(ctx, true); len(gs) != 0 {
		t.Errorf("groups made: %+v", gs)
	}
}

// A session in a set leaves it as it moves into the fan-out, and its set's
// other sessions stay. One that was in another fan-out leaves that one's runs.
func TestAFanOutFromSessionsTakesThemOutOfTheirSetsAndFanOuts(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	dir := t.TempDir()
	old, err := d.fanOutNew(ctx, ipc.FanOutNewRequest{Prompt: "first", Dir: dir, Runs: []ipc.FanOutRun{run(core.HarnessClaude), run(core.HarnessClaude)}})
	must(t, err)
	var ids []string
	for _, s := range old.Sessions {
		ids = append(ids, s.ID)
		cs, err := d.store.Session(ctx, s.ID)
		must(t, err)
		cs.Status = core.StatusDone
		must(t, d.store.UpdateSession(ctx, cs))
	}
	mate, err := d.newSession(ctx, ipc.NewRequest{Cwd: dir, HarnessKind: core.HarnessClaude})
	must(t, err)
	_, err = d.store.CreateSet(ctx, "set-1", ids[0], mate.ID)
	must(t, err)

	out, err := d.fanOutNew(ctx, ipc.FanOutNewRequest{Prompt: "second", Sessions: ids})
	must(t, err)
	if m, _ := d.store.Session(ctx, mate.ID); m.GroupID == out.Group.ID {
		t.Error("the set's other session moved too")
	}
	if s, _ := d.store.Session(ctx, ids[0]); s.SetID != "" {
		t.Errorf("still in its set: %+v", s)
	}
	if g, _ := d.store.Group(ctx, old.Group.ID); len(g.FanOut.Runs) != 0 {
		t.Errorf("the old fan-out keeps runs %+v", g.FanOut.Runs)
	}
}
