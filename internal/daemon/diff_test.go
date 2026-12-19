package daemon

import (
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/gitdiff"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/worktree"
)

// diffRepo is a repo with a committed app/main.go that has changed since, and
// a new file.
func diffRepo(t *testing.T) string {
	t.Helper()
	dir, err := filepath.EvalSymlinks(t.TempDir())
	must(t, err)
	must(t, os.MkdirAll(filepath.Join(dir, "app"), 0o700))
	file := filepath.Join(dir, "app", "main.go")
	must(t, os.WriteFile(file, []byte("one\ntwo\n"), 0o600))
	for _, args := range [][]string{{"init", "-q", "-b", "main"}, {"add", "."},
		{"-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "-q", "-m", "first"}} {
		c := exec.Command("git", append([]string{"-C", dir}, args...)...)
		c.Env = worktree.WithoutGitVars(os.Environ())
		if out, err := c.CombinedOutput(); err != nil {
			t.Fatalf("git %v: %v\n%s", args, err, out)
		}
	}
	must(t, os.WriteFile(file, []byte("one\n2\n"), 0o600))
	must(t, os.WriteFile(filepath.Join(dir, "new.txt"), []byte("n\n"), 0o600))
	return dir
}

func TestDiffListsFilesThenOneFilesHunks(t *testing.T) {
	p := testPaths(t)
	dir := diffRepo(t)
	id := seedSession(t, p, &core.Session{HarnessKind: core.HarnessTerminal, Status: core.StatusUnknown, Cwd: dir})
	plain := seedSession(t, p, &core.Session{HarnessKind: core.HarnessTerminal, Status: core.StatusUnknown, Cwd: t.TempDir()})
	start(t, p)
	c := dial(t, p)

	var d ipc.Diff
	must(t, c.Call(ipc.OpSessionDiff, ipc.DiffRequest{ID: id}, &d))
	if len(d.Files) != 2 || d.Files[0].Path != "app/main.go" || d.Files[1].Path != "new.txt" || d.Files[0].Hunks != nil ||
		!d.Files[0].Uncommitted || d.Base != "HEAD" || d.Root != dir {
		t.Fatalf("diff: %+v", d)
	}
	d = ipc.Diff{}
	must(t, c.Call(ipc.OpSessionDiff, ipc.DiffRequest{ID: id, Path: "app/main.go"}, &d))
	if len(d.Files) != 1 || len(d.Files[0].Hunks) != 1 || len(d.Files[0].Hunks[0].Lines) != 3 {
		t.Fatalf("one file: %+v", d)
	}
	for _, tc := range []struct {
		r    ipc.DiffRequest
		code string
	}{
		{ipc.DiffRequest{ID: "nope"}, ipc.CodeNotFound},
		{ipc.DiffRequest{ID: plain}, ipc.CodeNotSupported}, // not a repo
	} {
		if err := c.Call(ipc.OpSessionDiff, tc.r, nil); codeOf(err) != tc.code {
			t.Errorf("%+v: %v, want %s", tc.r, err, tc.code)
		}
	}
}

func TestExplainAsksTheAgent(t *testing.T) {
	p := testPaths(t)
	dir := diffRepo(t)
	typed := &sent{}
	agent := func(st core.Status, cwd string) string {
		return seedSession(t, p, &core.Session{HarnessKind: core.HarnessClaude, ClaudeSessionID: "c-" + string(st) + cwd, Status: st, Cwd: cwd})
	}
	busy := agent(core.StatusBusy, filepath.Join(dir, "app"))
	waiting := agent(core.StatusWaiting, dir)
	paused := agent(core.StatusPaused, dir)
	starting := agent(core.StatusStarting, dir)
	shell := seedSession(t, p, &core.Session{HarnessKind: core.HarnessTerminal, Status: core.StatusUnknown, Cwd: dir})
	start(t, p, func(c *Config) {
		c.Hosts, c.SendToHost = &fakeHosts{paths: p}, typed.send
	})
	c := dial(t, p)

	// Some lines, to an agent that's busy: its own queue takes it. The path
	// is from the agent's folder.
	must(t, c.Call(ipc.OpSessionExplain, ipc.ExplainRequest{ID: busy, Path: "app/main.go", Lines: []gitdiff.DiffLine{
		{Kind: gitdiff.Context, Old: 1, New: 1, Text: "one"},
		{Kind: gitdiff.Delete, Old: 2, Text: "two ``` \x1b[201~", Uncommitted: true},
		{Kind: gitdiff.Add, New: 2, Text: "2", Uncommitted: true},
	}}, nil))
	want := pasteStart + "Explain this change in main.go, lines 1-2 (not committed yet):\n\n" +
		"````diff\n one\n-two ``` [201~\n+2\n````\n\nSay what it does and why. Don't change any files." + pasteEnd + "|\r"
	if got := typed.all(); got != want {
		t.Errorf("typed:\n%q\nwant:\n%q", got, want)
	}

	typed.keys = nil
	must(t, c.Call(ipc.OpSessionExplain, ipc.ExplainRequest{ID: busy, Path: "new.txt"}, nil))
	if got := typed.all(); !strings.Contains(got, "Explain the changes in ../new.txt (not committed yet; git doesn't track the file yet).") {
		t.Errorf("a whole file: %q", got)
	}

	typed.keys = nil
	for _, tc := range []struct{ id, path, why string }{
		{waiting, "new.txt", "waiting for your answer"},
		{paused, "new.txt", "isn't running"},
		{starting, "new.txt", "still starting"},
		{shell, "new.txt", "no agent"},
		{busy, "same.txt", "no changes"},
		{busy, "", "needs a file"},
	} {
		if err := c.Call(ipc.OpSessionExplain, ipc.ExplainRequest{ID: tc.id, Path: tc.path}, nil); err == nil || !strings.Contains(err.Error(), tc.why) {
			t.Errorf("explain %q: %v, want %q", tc.path, err, tc.why)
		}
	}
	long := []gitdiff.DiffLine{{Kind: gitdiff.Add, New: 1, Text: strings.Repeat("x", ipc.ExplainMax)}}
	if err := c.Call(ipc.OpSessionExplain, ipc.ExplainRequest{ID: busy, Path: "new.txt", Lines: long}, nil); err == nil || !strings.Contains(err.Error(), "fewer lines") {
		t.Errorf("too much: %v", err)
	}
	if got := typed.all(); got != "" {
		t.Errorf("a refused explain typed %q", got)
	}

	for _, s := range snapshot(t, c).Sessions {
		has := func(x string) bool { return slices.Contains(s.Capabilities, x) }
		if !has(core.CanDiff) || has(core.CanExplain) != (s.ID != shell && s.ID != paused) {
			t.Errorf("%s (%s) may %v", s.HarnessKind, s.Status, s.Capabilities)
		}
	}
}

// A permission that comes up while the prompt is pasted isn't answered by
// its Return.
func TestExplainStopsWhenAPermissionComesUp(t *testing.T) {
	p := testPaths(t)
	typed := &sent{}
	var c *ipc.Conn
	var s *ipc.Session
	var send func(*ipc.Session, string, string)
	dir := diffRepo(t)
	sessionsHere(t)
	start(t, p, func(cfg *Config) {
		cfg.Hosts = &fakeHosts{paths: p}
		cfg.SendToHost = func(id string, data []byte) error {
			if strings.HasPrefix(string(data), pasteStart) {
				send(s, "PermissionRequest", permission)
			}
			return typed.send(id, data)
		}
	})
	c = dial(t, p)
	other := dial(t, p)
	s = newSess(t, c, ipc.NewRequest{Cwd: dir})
	send = eventSender(t, other)
	send(s, "Stop", finished)
	err := c.Call(ipc.OpSessionExplain, ipc.ExplainRequest{ID: s.ID, Path: "new.txt"}, nil)
	if err == nil || !strings.Contains(err.Error(), "waiting for your answer") || strings.Contains(typed.all(), "\r") {
		t.Errorf("explain: %v, typed %q", err, typed.all())
	}
}

func TestExplainSaysWhichLines(t *testing.T) {
	for want, lines := range map[string][]gitdiff.DiffLine{
		"":                    {{Kind: gitdiff.Note}},
		", line 4":            {{Kind: gitdiff.Add, New: 4}},
		", lines 4-6":         {{Old: 1, New: 4}, {Old: 2}, {New: 6}},
		", removed line 3":    {{Kind: gitdiff.Delete, Old: 3}},
		", removed lines 3-4": {{Kind: gitdiff.Delete, Old: 3}, {Kind: gitdiff.Delete, Old: 4}},
	} {
		if got := lineRange(lines); got != want {
			t.Errorf("%+v: %q, want %q", lines, got, want)
		}
	}
}

func TestExplainSaysWhetherItsCommitted(t *testing.T) {
	mine, old := gitdiff.DiffLine{Kind: gitdiff.Add, New: 1, Uncommitted: true}, gitdiff.DiffLine{Kind: gitdiff.Delete, Old: 1}
	around := gitdiff.DiffLine{Kind: gitdiff.Context, Old: 2, New: 2}
	file := func(base, status string, uncommitted bool, lines ...gitdiff.DiffLine) *gitdiff.Diff {
		return &gitdiff.Diff{Base: base, Files: []gitdiff.ChangedFile{{Status: status, Uncommitted: uncommitted, Hunks: []gitdiff.Hunk{{Lines: lines}}}}}
	}
	both := file("main", gitdiff.Modified, true, old, around, mine)
	for _, tc := range []struct {
		lines []gitdiff.DiffLine
		g     *gitdiff.Diff
		want  string
	}{
		{nil, both, "since this branch left main, with some of it not committed yet"},
		{[]gitdiff.DiffLine{around, mine}, both, "not committed yet"},
		{[]gitdiff.DiffLine{old, around}, both, "committed since this branch left main"},
		{nil, file("main", gitdiff.Modified, false, old), "committed since this branch left main"},
		{nil, file("main", gitdiff.Modified, true), "since this branch left main, with some of it not committed yet"}, // a binary file
		{nil, file("HEAD", gitdiff.Modified, true), "not committed yet"},
		{nil, file("main", gitdiff.Reverted, true), "what isn't committed yet undoes what the commits since this branch left main did"},
	} {
		if got := whichChange(tc.lines, tc.g); got != tc.want {
			t.Errorf("%+v of %+v: %q, want %q", tc.lines, tc.g, got, tc.want)
		}
	}
}

func TestDiffAndExplainTargetAnotherWorktree(t *testing.T) {
	p := testPaths(t)
	typed := &sent{}
	sessionsHere(t)
	start(t, p, func(cfg *Config) {
		cfg.Hosts = &fakeHosts{paths: p}
		cfg.SendToHost = typed.send
	})
	c := dial(t, p)
	other := dial(t, p)
	dir := diffRepo(t)
	wtBase, err := filepath.EvalSymlinks(t.TempDir())
	must(t, err)
	wtDir := filepath.Join(wtBase, "wt-branch")
	cmd := exec.Command("git", "-C", dir, "worktree", "add", "-b", "feat-wt", wtDir)
	cmd.Env = worktree.WithoutGitVars(os.Environ())
	if out, err := cmd.CombinedOutput(); err != nil {
		t.Fatalf("git worktree add: %v\n%s", err, out)
	}
	must(t, os.WriteFile(filepath.Join(wtDir, "wt.txt"), []byte("hello from wt\n"), 0o600))

	s := newSess(t, c, ipc.NewRequest{Cwd: dir})
	eventSender(t, other)(s, "Stop", finished)

	var d ipc.Diff
	must(t, c.Call(ipc.OpSessionDiff, ipc.DiffRequest{ID: s.ID, Worktree: wtDir}, &d))
	if d.Branch != "feat-wt" || len(d.Worktrees) != 2 || !d.Worktrees[0].Current {
		t.Fatalf("diff: branch=%q wts=%+v", d.Branch, d.Worktrees)
	}
	if len(d.Files) != 1 || d.Files[0].Path != "wt.txt" {
		t.Fatalf("files: %+v", d.Files)
	}

	must(t, c.Call(ipc.OpSessionExplain, ipc.ExplainRequest{ID: s.ID, Worktree: wtDir, Path: "wt.txt"}, nil))
	if got := typed.all(); !strings.Contains(got, "in worktree feat-wt") || !strings.Contains(got, "wt.txt") {
		t.Errorf("explain prompt missing worktree context: %q", got)
	}

	err = c.Call(ipc.OpSessionDiff, ipc.DiffRequest{ID: s.ID, Worktree: t.TempDir()}, &d)
	if err == nil || !strings.Contains(err.Error(), "worktree") {
		t.Errorf("invalid worktree: %v", err)
	}
}
