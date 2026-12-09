package worktree

import (
	"context"
	"errors"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

// repo makes a git repo with one commit and a sub folder, and returns its
// path, symlinks resolved.
func repo(t *testing.T) string {
	t.Helper()
	dir, err := filepath.EvalSymlinks(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	dir = filepath.Join(dir, "My Repo")
	if err := os.MkdirAll(filepath.Join(dir, "app"), 0o750); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, "app", "main.go"), []byte("package main\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	for _, args := range [][]string{
		{"init", "-q", "-b", "main"},
		{"add", "."},
		{"-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "-q", "-m", "first"},
	} {
		run(t, dir, args...)
	}
	return dir
}

func run(t *testing.T, dir string, args ...string) string {
	t.Helper()
	c := exec.Command("git", append([]string{"-C", dir}, args...)...)
	c.Env = WithoutGitVars(os.Environ())
	out, err := c.CombinedOutput()
	if err != nil {
		t.Fatalf("git %v: %v\n%s", args, err, out)
	}
	return strings.TrimSpace(string(out))
}

func TestAddMakesABranchAndStartsAtTheSamePlace(t *testing.T) {
	r, base := repo(t), t.TempDir()
	w, err := Add(context.Background(), filepath.Join(r, "app"), base, "Fix login!")
	if err != nil {
		t.Fatal(err)
	}
	if want := filepath.Join(base, "my-repo", "fix-login"); w.Path != want {
		t.Errorf("Path = %s, want %s", w.Path, want)
	}
	if w.Dir != filepath.Join(w.Path, "app") {
		t.Errorf("Dir = %s, want the app folder inside it", w.Dir)
	}
	if w.Branch != "acmd/fix-login" {
		t.Errorf("Branch = %s", w.Branch)
	}
	if _, err := os.Stat(filepath.Join(w.Dir, "main.go")); err != nil {
		t.Errorf("the worktree has no checkout: %v", err)
	}
	if got := run(t, w.Path, "branch", "--show-current"); got != "acmd/fix-login" {
		t.Errorf("checked out %q", got)
	}
}

// Beside puts a repo's worktrees next to it; Inside puts them in its
// .worktrees folder, which its own checkout then ignores, said once.
func TestWorktreesBesideAndInsideTheRepo(t *testing.T) {
	ctx := context.Background()
	r := repo(t)
	w, err := Add(ctx, r, Beside, "fix login")
	if err != nil {
		t.Fatal(err)
	}
	if want := filepath.Join(filepath.Dir(r), "My Repo.worktrees", "fix-login"); w.Path != want {
		t.Errorf("beside: %s, want %s", w.Path, want)
	}
	for _, name := range []string{"one", "two"} {
		w, err := Add(ctx, filepath.Join(r, "app"), Inside, name)
		if err != nil {
			t.Fatal(err)
		}
		if want := filepath.Join(r, ".worktrees", name); w.Path != want || w.Dir != filepath.Join(want, "app") {
			t.Errorf("inside: %s in %s", w.Path, w.Dir)
		}
	}
	if st := run(t, r, "status", "--porcelain"); st != "" {
		t.Errorf("the repo lists its worktrees: %q", st)
	}
	b, err := os.ReadFile(filepath.Join(r, ".git", "info", "exclude"))
	if err != nil || strings.Count(string(b), "/.worktrees/") != 1 {
		t.Errorf("exclude: %v %q", err, b)
	}
}

func TestAddNumbersANameThatsTaken(t *testing.T) {
	r, base := repo(t), t.TempDir()
	run(t, r, "branch", "acmd/review")
	w, err := Add(context.Background(), r, base, "review")
	if err != nil {
		t.Fatal(err)
	}
	if w.Branch != "acmd/review-2" || filepath.Base(w.Path) != "review-2" {
		t.Fatalf("got %s at %s, want acmd/review-2", w.Branch, w.Path)
	}
	w3, err := Add(context.Background(), r, base, "review")
	if err != nil {
		t.Fatal(err)
	}
	if w3.Branch != "acmd/review-3" {
		t.Errorf("third = %s", w3.Branch)
	}
}

func TestAddRefusesAFolderOutsideARepo(t *testing.T) {
	_, err := Add(context.Background(), t.TempDir(), t.TempDir(), "x")
	if !errors.Is(err, ErrNotRepo) {
		t.Fatalf("err = %v, want ErrNotRepo", err)
	}
}

func TestRemoveKeepsTheBranch(t *testing.T) {
	r := repo(t)
	w, err := Add(context.Background(), r, t.TempDir(), "done")
	if err != nil {
		t.Fatal(err)
	}
	if err := Remove(context.Background(), w.Path); err != nil {
		t.Fatal(err)
	}
	if _, err := os.Stat(w.Path); !errors.Is(err, os.ErrNotExist) {
		t.Errorf("the worktree is still there: %v", err)
	}
	if got := run(t, r, "branch", "--list", w.Branch); got == "" {
		t.Error("the branch went with it")
	}
}

func TestRemoveLeavesAWorktreeWithChanges(t *testing.T) {
	r := repo(t)
	w, err := Add(context.Background(), r, t.TempDir(), "wip")
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(w.Path, "notes.txt"), []byte("mine"), 0o600); err != nil {
		t.Fatal(err)
	}
	err = Remove(context.Background(), w.Path)
	if !errors.Is(err, ErrChanged) {
		t.Fatalf("err = %v, want ErrChanged", err)
	}
	if _, err := os.Stat(filepath.Join(w.Path, "notes.txt")); err != nil {
		t.Errorf("your file went: %v", err)
	}
}

func TestRemoveOfAGoneWorktreeIsFine(t *testing.T) {
	if err := Remove(context.Background(), filepath.Join(t.TempDir(), "gone")); err != nil {
		t.Fatal(err)
	}
}

func TestDiscardTakesTheBranchToo(t *testing.T) {
	r := repo(t)
	w, err := Add(context.Background(), r, t.TempDir(), "failed")
	if err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(w.Path, "setup.log"), []byte("x"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := Discard(context.Background(), w); err != nil {
		t.Fatal(err)
	}
	if got := run(t, r, "branch", "--list", w.Branch); got != "" {
		t.Errorf("the branch stayed: %q", got)
	}
}

func TestSlug(t *testing.T) {
	for in, want := range map[string]string{
		"Fix the login page":      "fix-the-login-page",
		"  ":                      "",
		"Ünïcode → names":         "n-code-names",
		strings.Repeat("ab ", 30): "ab-ab-ab-ab-ab-ab-ab-ab-ab-ab-ab-ab-ab-a",
	} {
		if got := Slug(in); got != want {
			t.Errorf("Slug(%q) = %q, want %q", in, got, want)
		}
	}
}
