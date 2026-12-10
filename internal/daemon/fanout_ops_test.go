package daemon

import (
	"context"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
)

func run(kind string, settings ...string) ipc.FanOutRun {
	r := ipc.FanOutRun{HarnessKind: kind}
	for _, kv := range settings {
		k, v, _ := strings.Cut(kv, "=")
		if r.Settings == nil {
			r.Settings = map[string][]string{}
		}
		r.Settings[k] = append(r.Settings[k], v)
	}
	return r
}

func names(sessions []*ipc.Session) []string {
	var out []string
	for _, s := range sessions {
		out = append(out, s.Name)
	}
	return out
}

// A fan-out starts its prompt in each run's harness, a session each, named
// after the fan-out, the harness and the model, inside the group it's made in.
func TestAFanOutStartsThePromptInEachHarness(t *testing.T) {
	d, fh, _, _ := jobDaemon(t)
	ctx := context.Background()
	top, err := d.store.CreateGroup(ctx, "", "work", "")
	must(t, err)
	dir := t.TempDir()

	out, err := d.fanOutNew(ctx, ipc.FanOutNewRequest{
		Prompt: "# Fix the login bug\n\nUsers can't sign in.", Dir: dir, GroupID: top.ID,
		Runs: []ipc.FanOutRun{run(core.HarnessClaude, "model=opus"), run(core.HarnessClaude, "model=sonnet"), run(core.HarnessAntigravity)},
	})
	must(t, err)
	want := []string{"Fix the login bug - Claude (opus)", "Fix the login bug - Claude (sonnet)", "Fix the login bug - Antigravity"}
	if got := names(out.Sessions); !slices.Equal(got, want) {
		t.Fatalf("sessions %q, want %q", got, want)
	}
	g := out.Group
	if g.Name != "Fix the login bug" || g.Kind != core.GroupFanOut || g.Parent != top.ID {
		t.Fatalf("fan-out %+v", g)
	}
	if g.FanOut.Dir != dir || g.FanOut.Worktree || len(g.FanOut.Runs) != 3 {
		t.Fatalf("fan-out %+v", g.FanOut)
	}
	if r := g.FanOut.Runs[0]; r.SessionID != out.Sessions[0].ID || r.HarnessKind != core.HarnessClaude || r.Settings["model"][0] != "opus" {
		t.Errorf("first run %+v", r)
	}
	for i, r := range fh.requests() {
		if r.Prompt != "" || heldPrompt(d.cfg.Paths, r.ID) != "# Fix the login bug\n\nUsers can't sign in." || r.Dir != dir {
			t.Errorf("session %d: prompt %q, held %q, in %s", i, r.Prompt, heldPrompt(d.cfg.Paths, r.ID), r.Dir)
		}
	}
	reqs := fh.requests() // they start at once, in any order
	i := slices.IndexFunc(reqs, func(r HostRequest) bool { return r.Name == want[1] })
	if i < 0 || !slices.Contains(sessionArgs(reqs[i]), "sonnet") {
		t.Errorf("the second run's flags have no model: %+v", reqs)
	}
	for _, s := range out.Sessions {
		if s.GroupID != g.ID {
			t.Errorf("%s is in %q, not the fan-out", s.Name, s.GroupID)
		}
	}
	// Kept as it was made.
	if runs := fanOutRuns(t, d, g.ID); len(runs) != 3 {
		t.Errorf("kept runs %v", runs)
	}
}

// The same harness twice gets numbered names, and so does a fan-out whose
// name is taken.
func TestFanOutNamesAreNumberedWhenTaken(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	req := ipc.FanOutNewRequest{Name: "try it", Prompt: "go", Dir: t.TempDir(), Runs: []ipc.FanOutRun{run(core.HarnessClaude), run(core.HarnessClaude)}}
	out, err := d.fanOutNew(ctx, req)
	must(t, err)
	if got := names(out.Sessions); !slices.Equal(got, []string{"try it - Claude", "try it - Claude - 2"}) {
		t.Fatalf("sessions %q", got)
	}
	again, err := d.fanOutNew(ctx, req)
	must(t, err)
	if again.Group.Name != "try it 2" {
		t.Errorf("second fan-out %q", again.Group.Name)
	}
	more, err := d.fanOutAdd(ctx, ipc.FanOutAddRequest{GroupID: out.Group.ID, Runs: []ipc.FanOutRun{run(core.HarnessClaude)}})
	must(t, err)
	if got := names(more.Sessions); !slices.Equal(got, []string{"try it - Claude - 3"}) {
		t.Errorf("added %q", got)
	}
	if runs := fanOutRuns(t, d, out.Group.ID); len(runs) != 3 {
		t.Errorf("runs after add %v", runs)
	}
}

// In a git repo each session gets its own worktree unless asked not to;
// outside one, asking for worktrees fails.
func TestFanOutWorktrees(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	repo := gitRepo(t)
	writeConfigFile(t, d, "[worktrees]\nfolder = \""+t.TempDir()+"\"\n")
	runs := []ipc.FanOutRun{run(core.HarnessClaude, "model=opus"), run(core.HarnessAntigravity)}

	out, err := d.fanOutNew(ctx, ipc.FanOutNewRequest{Prompt: "fix login", Dir: repo, Runs: runs})
	must(t, err)
	if !out.Group.FanOut.Worktree {
		t.Error("a fan-out in a repo has no worktrees")
	}
	a, b := out.Sessions[0].Worktree, out.Sessions[1].Worktree
	if a == "" || b == "" || a == b {
		t.Fatalf("worktrees %q and %q", a, b)
	}
	if _, err := os.Stat(filepath.Join(a, ".git")); err != nil {
		t.Errorf("no worktree at %s: %v", a, err)
	}

	off, err := d.fanOutNew(ctx, ipc.FanOutNewRequest{Prompt: "in place", Dir: repo, Worktree: new(false), Runs: runs})
	must(t, err)
	if off.Sessions[0].Worktree != "" || off.Sessions[0].Cwd != repo || off.Group.FanOut.Worktree {
		t.Errorf("--no-worktree: %+v", off.Sessions[0])
	}

	if _, err := d.fanOutNew(ctx, ipc.FanOutNewRequest{Prompt: "x", Dir: t.TempDir(), Worktree: new(true), Runs: runs}); err == nil || !strings.Contains(err.Error(), "git repository") {
		t.Errorf("worktrees outside a repo: %v", err)
	}
}

// A fan-out's worktrees go where it says, beside or inside the repo or in a
// folder, and the ones it adds later go there too.
func TestAFanOutsWorktreesGoWhereItSays(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	repo, err := filepath.EvalSymlinks(gitRepo(t)) // git gives the real path
	must(t, err)
	claude := []ipc.FanOutRun{run(core.HarnessClaude)}
	out, err := d.fanOutNew(ctx, ipc.FanOutNewRequest{Prompt: "fix", Dir: repo, WorktreeFolder: "inside", Runs: claude})
	must(t, err)
	if want := filepath.Join(repo, ".worktrees", "fix-claude"); out.Sessions[0].Worktree != want || out.Group.FanOut.WorktreeFolder != "inside" {
		t.Errorf("inside: %s, kept %q", out.Sessions[0].Worktree, out.Group.FanOut.WorktreeFolder)
	}
	more, err := d.fanOutAdd(ctx, ipc.FanOutAddRequest{GroupID: out.Group.ID, Runs: claude})
	must(t, err)
	if filepath.Dir(more.Sessions[0].Worktree) != filepath.Join(repo, ".worktrees") {
		t.Errorf("added: %s", more.Sessions[0].Worktree)
	}
	base := t.TempDir()
	out, err = d.fanOutNew(ctx, ipc.FanOutNewRequest{Prompt: "elsewhere", Dir: repo, WorktreeFolder: base, Runs: claude})
	must(t, err)
	if filepath.Dir(filepath.Dir(out.Sessions[0].Worktree)) != base {
		t.Errorf("in a folder: %s", out.Sessions[0].Worktree)
	}
	// acmd's own folder, whatever the worktrees.folder setting says.
	out, err = d.fanOutNew(ctx, ipc.FanOutNewRequest{Prompt: "ours", Dir: repo, WorktreeFolder: "state", Runs: claude})
	must(t, err)
	if want := filepath.Join(d.cfg.Paths.StateDir, "worktrees"); filepath.Dir(filepath.Dir(out.Sessions[0].Worktree)) != want {
		t.Errorf("in acmd's folder: %s, want it in %s", out.Sessions[0].Worktree, want)
	}
	// No worktrees: nowhere to keep.
	out, err = d.fanOutNew(ctx, ipc.FanOutNewRequest{Prompt: "here", Dir: repo, Worktree: new(false), WorktreeFolder: "beside", Runs: claude})
	must(t, err)
	if out.Group.FanOut.WorktreeFolder != "" {
		t.Errorf("kept %q without worktrees", out.Group.FanOut.WorktreeFolder)
	}
	if _, err := d.fanOutNew(ctx, ipc.FanOutNewRequest{Prompt: "x", Dir: repo, WorktreeFolder: "wt", Runs: claude}); err == nil || !strings.Contains(err.Error(), "whole path") {
		t.Errorf("a relative folder: %v", err)
	}
}

// A fan-out needs a prompt, an agent to run it in, a folder, and a top-level
// group or folder to go in.
func TestAFanOutNeedsWhatItRuns(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	dir := t.TempDir()
	claude := []ipc.FanOutRun{run(core.HarnessClaude)}
	fo, _ := fanOutWith(t, d, "")
	for name, req := range map[string]ipc.FanOutNewRequest{
		"no prompt":       {Prompt: "  ", Dir: dir, Runs: claude},
		"no runs":         {Prompt: "go", Dir: dir},
		"a terminal":      {Prompt: "go", Dir: dir, Runs: []ipc.FanOutRun{{HarnessKind: core.HarnessTerminal}}},
		"no folder":       {Prompt: "go", Dir: filepath.Join(dir, "missing"), Runs: claude},
		"in a fan-out":    {Prompt: "go", Dir: dir, GroupID: fo.ID, Runs: claude},
		"no such group":   {Prompt: "go", Dir: dir, GroupID: "01NONE", Runs: claude},
		"no such space":   {Prompt: "go", Dir: dir, WorkspaceID: "01NONE", Runs: claude},
		"unknown kind":    {Prompt: "go", Dir: dir, Runs: []ipc.FanOutRun{{HarnessKind: "vim"}}},
		"unknown harness": {Prompt: "go", Dir: dir, Runs: []ipc.FanOutRun{{HarnessID: "01NONE"}}},
	} {
		if _, err := d.fanOutNew(ctx, req); err == nil {
			t.Errorf("%s: made a fan-out", name)
		}
	}
	groups, err := d.store.Groups(ctx, true)
	must(t, err)
	if len(groups) != 1 {
		t.Errorf("a failed fan-out was kept: %d groups", len(groups))
	}
}

// A run that can't start is said, and the others start anyway.
func TestARunThatCantStartLeavesTheOthers(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	out, err := d.fanOutNew(ctx, ipc.FanOutNewRequest{Prompt: "go", Dir: t.TempDir(), Runs: []ipc.FanOutRun{
		run(core.HarnessClaude), {HarnessID: "01NONE"}, run(core.HarnessClaude, "effort=enormous"),
	}})
	must(t, err)
	if len(out.Sessions) != 1 || len(out.Failed) != 2 {
		t.Fatalf("started %q, failed %+v", names(out.Sessions), out.Failed)
	}
	if out.Failed[0].Harness != "01NONE" || out.Failed[1].Harness != "Claude" || !strings.Contains(out.Failed[1].Error, "Effort") {
		t.Errorf("failed %+v", out.Failed)
	}
	if runs := fanOutRuns(t, d, out.Group.ID); len(runs) != 1 {
		t.Errorf("kept runs %v", runs)
	}
}

// Only a fan-out that's live takes more runs.
func TestAddingToAFanOut(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	plain, err := d.store.CreateGroup(ctx, "", "plain", "")
	must(t, err)
	claude := []ipc.FanOutRun{run(core.HarnessClaude)}
	if _, err := d.fanOutAdd(ctx, ipc.FanOutAddRequest{GroupID: plain.ID, Runs: claude}); err == nil || !strings.Contains(err.Error(), "isn't a fan-out") {
		t.Errorf("added to a plain group: %v", err)
	}
	if _, err := d.fanOutAdd(ctx, ipc.FanOutAddRequest{GroupID: "01NONE", Runs: claude}); err == nil {
		t.Error("added to no group")
	}
	fo, _ := fanOutWith(t, d, "", core.HarnessClaude)
	if _, err := d.fanOutAdd(ctx, ipc.FanOutAddRequest{GroupID: fo.ID}); err == nil {
		t.Error("added nothing")
	}
	if _, err := d.fanOutAdd(ctx, ipc.FanOutAddRequest{GroupID: fo.ID, Runs: []ipc.FanOutRun{{HarnessID: "01NONE"}}}); err == nil {
		t.Error("added a run that can't start")
	}
	out, err := d.fanOutAdd(ctx, ipc.FanOutAddRequest{GroupID: fo.ID, Runs: []ipc.FanOutRun{run(core.HarnessAntigravity)}})
	must(t, err)
	if out.Sessions[0].GroupID != fo.ID || out.Sessions[0].Cwd != fo.FanOut.Dir {
		t.Errorf("added %+v", out.Sessions[0])
	}
	if runs := fanOutRuns(t, d, fo.ID); len(runs) != 2 {
		t.Errorf("runs %v", runs)
	}
	must(t, d.store.SetGroupArchived(ctx, fo.ID, true))
	if _, err := d.fanOutAdd(ctx, ipc.FanOutAddRequest{GroupID: fo.ID, Runs: claude}); err == nil || !strings.Contains(err.Error(), "archived") {
		t.Errorf("added to an archived fan-out: %v", err)
	}
}

// With no folder given, a fan-out starts in its group's folder.
func TestAFanOutStartsInItsFolder(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	dir := t.TempDir()
	folder, err := d.store.CreateGroup(ctx, "", "shop", "")
	must(t, err)
	must(t, d.store.SetGroupPath(ctx, folder.ID, dir))
	out, err := d.fanOutNew(ctx, ipc.FanOutNewRequest{Prompt: "go", GroupID: folder.ID, Runs: []ipc.FanOutRun{run(core.HarnessClaude)}})
	must(t, err)
	if out.Group.FanOut.Dir != dir || out.Sessions[0].Cwd != dir {
		t.Errorf("dir %s, cwd %s, want %s", out.Group.FanOut.Dir, out.Sessions[0].Cwd, dir)
	}
}

func TestFanOutNames(t *testing.T) {
	for prompt, want := range map[string]string{
		"# Fix the login bug\n\nmore": "Fix the login bug",
		"  - review the README  ":     "review the README",
		"":                            "Fan-out",
		"Rewrite the whole checkout flow so that it takes one page instead of three": "Rewrite the whole checkout flow so that…",
	} {
		if got := fanOutName(prompt); got != want {
			t.Errorf("fanOutName(%q) = %q, want %q", prompt, got, want)
		}
	}
}
