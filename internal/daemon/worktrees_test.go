package daemon

import (
	"context"
	"errors"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/worktree"
)

// gitRepo makes a repo with one commit.
func gitRepo(t *testing.T) string {
	t.Helper()
	if _, err := exec.LookPath("git"); err != nil {
		t.Skip("no git")
	}
	repo := filepath.Join(t.TempDir(), "shop")
	if err := os.MkdirAll(repo, 0o750); err != nil {
		t.Fatal(err)
	}
	for _, args := range [][]string{{"init", "-q"}, {"-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "-q", "--allow-empty", "-m", "first"}} {
		git := exec.Command("git", append([]string{"-C", repo}, args...)...)
		git.Env = worktree.WithoutGitVars(os.Environ())
		if out, err := git.CombinedOutput(); err != nil {
			t.Fatalf("git %v: %v %s", args, err, out)
		}
	}
	return repo
}

func writeConfigFile(t *testing.T, d *Daemon, body string) {
	t.Helper()
	d.cfg.ConfigFile = filepath.Join(t.TempDir(), "config.toml")
	if err := os.WriteFile(d.cfg.ConfigFile, []byte(body), 0o600); err != nil {
		t.Fatal(err)
	}
}

// A session asked for in a worktree starts in a new one, in acmd's state
// folder unless worktrees.folder says otherwise, with the setup command.
func TestSessionInANewWorktree(t *testing.T) {
	d, fh, _, _ := jobDaemon(t)
	ctx := context.Background()
	repo := gitRepo(t)
	base := t.TempDir()
	writeConfigFile(t, d, "[worktrees]\nfolder = \""+base+"\"\nsetup = \"make deps\"\n")

	s, err := d.newSession(ctx, ipc.NewRequest{Cwd: repo, HarnessKind: core.HarnessClaude, Name: "Fix login", Branch: "Fix login"})
	if err != nil {
		t.Fatal(err)
	}
	want := filepath.Join(base, "shop", "fix-login")
	if s.Worktree != want || s.Cwd != want {
		t.Fatalf("worktree %q, cwd %q, want %s", s.Worktree, s.Cwd, want)
	}
	r := fh.requests()[0]
	if r.Dir != want || r.Setup != "make deps" {
		t.Errorf("host: dir %s, setup %q", r.Dir, r.Setup)
	}
	if _, err := os.Stat(filepath.Join(want, ".git")); err != nil {
		t.Errorf("no worktree: %v", err)
	}
	// Another of the same name gets the next number.
	s2, err := d.newSession(ctx, ipc.NewRequest{Cwd: repo, HarnessKind: core.HarnessClaude, Branch: "Fix login"})
	if err != nil || filepath.Base(s2.Worktree) != "fix-login-2" {
		t.Fatalf("second: %v %v", s2, err)
	}
	// With no branch, the worktree is named after the session, else its harness.
	s3, err := d.newSession(ctx, ipc.NewRequest{Cwd: repo, HarnessKind: core.HarnessClaude, Name: "Docs pass", Worktree: true})
	if err != nil || filepath.Base(s3.Worktree) != "docs-pass" {
		t.Fatalf("named after the session: %v %v", s3, err)
	}
	s4, err := d.newSession(ctx, ipc.NewRequest{Cwd: repo, HarnessKind: core.HarnessTerminal, Worktree: true})
	if err != nil || filepath.Base(s4.Worktree) != "terminal" {
		t.Fatalf("named after the harness: %v %v", s4, err)
	}
	// Off, it starts in the folder itself.
	s5, err := d.newSession(ctx, ipc.NewRequest{Cwd: repo, HarnessKind: core.HarnessClaude})
	if err != nil || s5.Worktree != "" || s5.Cwd != repo {
		t.Fatalf("no worktree asked for: %v %v", s5, err)
	}
}

// A start that fails leaves no worktree or branch behind: nothing ran in it.
func TestFailedStartDiscardsTheWorktree(t *testing.T) {
	d, fh, _, _ := jobDaemon(t)
	ctx := context.Background()
	repo := gitRepo(t)
	fh.fail = errors.New("no pty")
	if _, err := d.newSession(ctx, ipc.NewRequest{Cwd: repo, HarnessKind: core.HarnessClaude, Branch: "broken"}); err == nil {
		t.Fatal("started")
	}
	dir := filepath.Join(d.cfg.Paths.StateDir, "worktrees", "shop", "broken")
	if _, err := os.Stat(dir); !errors.Is(err, os.ErrNotExist) {
		t.Errorf("the worktree stayed: %v", err)
	}
	out, _ := exec.Command("git", "-C", repo, "branch", "--list", "acmd/broken").Output()
	if strings.TrimSpace(string(out)) != "" {
		t.Errorf("the branch stayed: %s", out)
	}
}

// A folder outside a repo can't have a worktree, and nothing starts.
func TestWorktreeNeedsARepo(t *testing.T) {
	d, fh, _, _ := jobDaemon(t)
	_, err := d.newSession(context.Background(), ipc.NewRequest{Cwd: t.TempDir(), HarnessKind: core.HarnessClaude, Worktree: true})
	if !errors.Is(err, worktree.ErrNotRepo) || len(fh.requests()) != 0 {
		t.Fatalf("err %v, %d started", err, len(fh.requests()))
	}
}

// The setup command is the folder's, else its parent folder's, else the
// workspace's, else worktrees.setup.
func TestWorktreeSetupComesFromTheNearestPlace(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	writeConfigFile(t, d, "[worktrees]\nsetup = \"global\"\n")
	st := d.store
	ws := &core.Workspace{Name: "Shop"}
	must(t, st.CreateWorkspace(ctx, ws))
	folder, err := st.CreateGroup(ctx, ws.ID, "API", "")
	must(t, err)
	must(t, st.SetGroupPath(ctx, folder.ID, t.TempDir()))
	inner, err := st.CreateGroup(ctx, ws.ID, "Bugs", "")
	must(t, err)
	must(t, st.SetGroupParent(ctx, inner.ID, folder.ID, 10))

	if got := d.worktreeSetup(ctx, inner.ID, ""); got != "global" {
		t.Errorf("nothing set: %q", got)
	}
	_, err = d.mutate(ctx, ipc.Mutation{Kind: ipc.MutWorkspaceSetup, WorkspaceID: ws.ID, Text: " npm ci "})
	must(t, err)
	if got := d.worktreeSetup(ctx, "", ws.ID); got != "npm ci" {
		t.Errorf("workspace's: %q", got)
	}
	_, err = d.mutate(ctx, ipc.Mutation{Kind: ipc.MutGroupSetup, GroupID: folder.ID, Text: "make"})
	must(t, err)
	if got := d.worktreeSetup(ctx, inner.ID, ""); got != "make" {
		t.Errorf("inside the folder: %q", got)
	}
	if got := d.worktreeSetup(ctx, "", core.DefaultWorkspace); got != "global" {
		t.Errorf("default workspace: %q", got)
	}
	// Only a folder has one.
	if _, err := d.mutate(ctx, ipc.Mutation{Kind: ipc.MutGroupSetup, GroupID: inner.ID, Text: "x"}); err == nil ||
		!strings.Contains(err.Error(), "not a folder") {
		t.Errorf("a group: %v", err)
	}
	snap, err := d.snapshot(ctx, "")
	must(t, err)
	for _, g := range snap.Groups {
		if g.ID == folder.ID && g.WorktreeSetup != "make" {
			t.Errorf("wire: %+v", g)
		}
	}
}

// Deleting a session removes its worktree and keeps its branch; one with
// changes stays, and the result says so.
func TestDeletingASessionRemovesItsWorktree(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	repo := gitRepo(t)
	start := func(name string) *core.Session {
		s, err := d.newSession(ctx, ipc.NewRequest{Cwd: repo, HarnessKind: core.HarnessClaude, Branch: name})
		must(t, err)
		s.Status, s.ArchivedAt = core.StatusArchived, time.Now()
		must(t, d.store.UpdateSession(ctx, s))
		return s
	}
	clean, dirty := start("clean"), start("dirty")
	must(t, os.WriteFile(filepath.Join(dirty.Worktree, "notes.md"), []byte("mine"), 0o600))

	out, err := d.mutate(ctx, ipc.Mutation{Kind: ipc.MutPurge, LocalIDs: []string{clean.ID, dirty.ID}})
	must(t, err)
	res := out.(ipc.Results).Results
	if !res[0].OK || res[0].Note != "" {
		t.Errorf("clean: %+v", res[0])
	}
	if !res[1].OK || !strings.Contains(res[1].Note, "Kept its worktree") {
		t.Errorf("dirty: %+v", res[1])
	}
	if _, err := os.Stat(clean.Worktree); !errors.Is(err, os.ErrNotExist) {
		t.Errorf("clean worktree stayed: %v", err)
	}
	if _, err := os.Stat(filepath.Join(dirty.Worktree, "notes.md")); err != nil {
		t.Errorf("your changes went: %v", err)
	}
	branches, _ := exec.Command("git", "-C", repo, "branch", "--list", "acmd/*").Output()
	if !strings.Contains(string(branches), "acmd/clean") {
		t.Errorf("the branch went: %s", branches)
	}
}

// A failed setup command shows on the session as an error.
func TestSetupFailedIsAnError(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	s, err := d.newSession(ctx, ipc.NewRequest{Cwd: t.TempDir(), HarnessKind: core.HarnessClaude})
	must(t, err)
	ev := ipc.HookEvent{Name: string(core.EventSetupFailed), At: time.Now(), Payload: []byte(`{"error":"The setup command failed (exit status 2)."}`),
		Context: ipc.HookContext{HostSession: s.ID}}
	must(t, d.ApplyHook(ctx, ev))
	got, err := d.store.Session(ctx, s.ID)
	must(t, err)
	if got.Status != core.StatusError || !strings.Contains(got.StatusDetail, "exit status 2") {
		t.Errorf("status %s %q", got.Status, got.StatusDetail)
	}
	// From no session of ours, it's ignored.
	ev.Context.HostSession = ""
	must(t, d.ApplyHook(ctx, ev))
}
