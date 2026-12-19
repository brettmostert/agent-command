package gitdiff

import (
	"context"
	"errors"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"

	"github.com/brettmostert/agent-command/internal/worktree"
)

func run(t *testing.T, dir string, args ...string) string {
	t.Helper()
	c := exec.Command("git", append([]string{"-C", dir, "-c", "user.name=t", "-c", "user.email=t@example.com"}, args...)...)
	c.Env = worktree.WithoutGitVars(os.Environ())
	out, err := c.CombinedOutput()
	if err != nil {
		t.Fatalf("git %v: %v\n%s", args, err, out)
	}
	return strings.TrimSpace(string(out))
}

func write(t *testing.T, dir, name, text string) {
	t.Helper()
	p := filepath.Join(dir, name)
	if err := os.MkdirAll(filepath.Dir(p), 0o750); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(p, []byte(text), 0o600); err != nil {
		t.Fatal(err)
	}
}

func commit(t *testing.T, dir string) {
	t.Helper()
	run(t, dir, "add", "-A")
	run(t, dir, "commit", "-q", "-m", "c")
}

// repo has one commit on main, with the files given as name, text pairs.
func repo(t *testing.T, files ...string) string {
	t.Helper()
	dir, err := filepath.EvalSymlinks(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	run(t, dir, "init", "-q", "-b", "main")
	if len(files) > 0 {
		for i := 0; i < len(files); i += 2 {
			write(t, dir, files[i], files[i+1])
		}
		commit(t, dir)
	}
	return dir
}

func list1(t *testing.T, dir string) *Diff {
	t.Helper()
	d, err := Files(context.Background(), dir)
	if err != nil {
		t.Fatal(err)
	}
	return d
}

func one(t *testing.T, dir, path string) ChangedFile {
	t.Helper()
	d, err := One(context.Background(), dir, path)
	if err != nil {
		t.Fatal(err)
	}
	if len(d.Files) != 1 {
		t.Fatalf("%s: %d files, want 1", path, len(d.Files))
	}
	return d.Files[0]
}

// summary is the files as "status path +added -removed", with a * on the ones
// that have changes not committed.
func summary(d *Diff) string {
	var out []string
	for _, f := range d.Files {
		s := fmt.Sprintf("%s %s +%d -%d", f.Status, f.Path, f.Added, f.Removed)
		if f.OldPath != "" {
			s += " from " + f.OldPath
		}
		if f.Binary {
			s += " binary"
		}
		if f.Untracked {
			s += " new"
		}
		if f.Uncommitted {
			s += " *"
		}
		out = append(out, s)
	}
	return strings.Join(out, "\n")
}

// body is the hunks' lines as "kind old new text", with a * on the ones not
// committed.
func body(f ChangedFile) string {
	var out []string
	for _, h := range f.Hunks {
		for _, l := range h.Lines {
			text := fmt.Sprintf("%s %d %d %s", l.Kind, l.Old, l.New, l.Text)
			if l.Uncommitted {
				text += " *"
			}
			out = append(out, text)
		}
	}
	return strings.Join(out, "\n")
}

func same(t *testing.T, what, got, want string) {
	t.Helper()
	if got != want {
		t.Errorf("%s:\n%s\nwant:\n%s", what, got, want)
	}
}

func TestUncommittedIsStagedUnstagedAndNewFiles(t *testing.T) {
	long := strings.Repeat("a line that stays\n", 20)
	dir := repo(t, "staged.txt", "a\n", "unstaged.txt", "a\nb\n", "gone.txt", "x\n", "old name.txt", long,
		"pic.bin", "\x00\x01", "same.txt", "s\n", ".gitignore", "secret.env\n")
	write(t, dir, "staged.txt", "a\nb\n")
	run(t, dir, "add", "staged.txt")
	write(t, dir, "unstaged.txt", "a\nc\n")
	run(t, dir, "rm", "-q", "gone.txt")
	run(t, dir, "mv", "old name.txt", "néw name.txt")
	write(t, dir, "pic.bin", "\x00\x02")
	write(t, dir, "sub/new.txt", "1\n2\n3")
	write(t, dir, "new.bin", "\x00")
	write(t, dir, "secret.env", "password")

	// From a folder inside the repo, the whole repo's changes show.
	d := list1(t, filepath.Join(dir, "sub"))
	same(t, "files", summary(d), `deleted gone.txt +0 -1 *
added new.bin +0 -0 binary new *
renamed néw name.txt +0 -0 from old name.txt *
modified pic.bin +0 -0 binary *
modified staged.txt +1 -0 *
added sub/new.txt +3 -0 new *
modified unstaged.txt +1 -1 *`)
	if d.Root != dir || d.Branch != "main" || d.Base != "HEAD" {
		t.Errorf("root %q, branch %q, base %q", d.Root, d.Branch, d.Base)
	}
	same(t, "a new file", body(one(t, dir, "sub/new.txt")), "add 0 1 1 *\nadd 0 2 2 *\nadd 0 3 3 *")
	same(t, "a change", body(one(t, dir, "unstaged.txt")), "context 1 1 a\ndelete 2 0 b *\nadd 0 2 c *")

	// A file git ignores, one that's unchanged and one outside aren't read.
	for _, p := range []string{"secret.env", "same.txt", "../x", "/etc/hosts"} {
		d, err := One(context.Background(), dir, p)
		if err != nil || len(d.Files) != 0 {
			t.Errorf("%s: %v, %v", p, d, err)
		}
	}
}

func TestReadingChangesNothingAndRunsNothingOfTheRepos(t *testing.T) {
	dir := repo(t, "a.txt", "a\n")
	ran := filepath.Join(t.TempDir(), "ran")
	script := filepath.Join(t.TempDir(), "x.sh")
	if err := os.WriteFile(script, []byte("#!/bin/sh\ntouch '"+ran+"'\n"), 0o700); err != nil { // #nosec G306 -- it has to run
		t.Fatal(err)
	}
	run(t, dir, "config", "diff.external", script)
	run(t, dir, "config", "core.fsmonitor", script)
	run(t, dir, "config", "diff.noprefix", "true")
	run(t, dir, "config", "color.ui", "always")
	write(t, dir, "a.txt", "b\n")
	before, err := os.ReadFile(filepath.Join(dir, ".git", "index"))
	if err != nil {
		t.Fatal(err)
	}
	same(t, "files", summary(list1(t, dir)), "modified a.txt +1 -1 *")
	same(t, "diff", body(one(t, dir, "a.txt")), "delete 1 0 a *\nadd 0 1 b *")
	after, err := os.ReadFile(filepath.Join(dir, ".git", "index"))
	if err != nil || string(before) != string(after) {
		t.Error("the index changed")
	}
	if _, err := os.Stat(ran); err == nil {
		t.Error("a program from the repo's settings ran")
	}
}

func TestBranchIsEverythingSinceItLeftTheDefaultBranch(t *testing.T) {
	dir := repo(t, "a.txt", "a\n")
	run(t, dir, "switch", "-q", "-c", "feature")
	write(t, dir, "committed.txt", "1\n")
	commit(t, dir)
	write(t, dir, "new.txt", "2\n")
	// main moves on: what it got since isn't the branch's.
	run(t, dir, "stash", "push", "-q", "-u")
	run(t, dir, "switch", "-q", "main")
	write(t, dir, "on-main.txt", "m\n")
	commit(t, dir)
	run(t, dir, "switch", "-q", "feature")
	run(t, dir, "stash", "pop", "-q")

	d := list1(t, dir)
	same(t, "the branch", summary(d), "added committed.txt +1 -0\nadded new.txt +1 -0 new *")
	if d.Base != "main" || d.Branch != "feature" {
		t.Errorf("base %q, branch %q", d.Base, d.Branch)
	}
}

func TestBranchComparesWithTheDefaultBranchItLeftLast(t *testing.T) {
	origin := repo(t, "a.txt", "a\n")
	dir := filepath.Join(t.TempDir(), "clone")
	run(t, origin, "clone", "-q", origin, dir)
	write(t, dir, "unpushed.txt", "u\n")
	commit(t, dir)

	// On main itself: what origin doesn't have.
	d := list1(t, dir)
	same(t, "main", summary(d), "added unpushed.txt +1 -0")
	if d.Base != "origin/main" {
		t.Errorf("base %q", d.Base)
	}
	// A branch from the unpushed main: main's commit isn't the branch's.
	run(t, dir, "switch", "-q", "-c", "feature")
	write(t, dir, "mine.txt", "m\n")
	commit(t, dir)
	d = list1(t, dir)
	same(t, "feature", summary(d), "added mine.txt +1 -0")
	if d.Base != "main" {
		t.Errorf("base %q", d.Base)
	}
}

func TestWhyThereIsNoDiff(t *testing.T) {
	if _, err := Files(context.Background(), t.TempDir()); !errors.Is(err, ErrNotRepo) {
		t.Errorf("no repo: %v", err)
	}
	if _, err := Files(context.Background(), filepath.Join(t.TempDir(), "gone")); err == nil || !strings.Contains(err.Error(), "isn't there") {
		t.Errorf("no folder: %v", err)
	}
}

func TestARepoWithNoCommitYet(t *testing.T) {
	dir := repo(t)
	write(t, dir, "staged.txt", "a\n")
	run(t, dir, "add", ".")
	write(t, dir, "new.txt", "b\n")
	d := list1(t, dir)
	same(t, "files", summary(d), "added new.txt +1 -0 new *\nadded staged.txt +1 -0 *")
	if d.Base != "" {
		t.Errorf("base %q", d.Base)
	}
	same(t, "staged", body(one(t, dir, "staged.txt")), "add 0 1 a *")
}

func TestAMergeConflictIsOneFile(t *testing.T) {
	dir := repo(t, "a.txt", "a\n")
	run(t, dir, "switch", "-q", "-c", "other")
	write(t, dir, "a.txt", "other\n")
	commit(t, dir)
	run(t, dir, "switch", "-q", "main")
	write(t, dir, "a.txt", "main\n")
	commit(t, dir)
	c := exec.Command("git", "-C", dir, "-c", "user.name=t", "-c", "user.email=t@example.com", "merge", "other")
	c.Env = worktree.WithoutGitVars(os.Environ())
	_ = c.Run() // it conflicts
	d := list1(t, dir)
	if len(d.Files) != 1 || d.Files[0].Status != Conflicted {
		t.Fatalf("files:\n%s", summary(d))
	}
	if got := body(one(t, dir, "a.txt")); !strings.Contains(got, "<<<<<<<") {
		t.Errorf("diff:\n%s", got)
	}
}

func TestLinesThatLookLikeGitsOwn(t *testing.T) {
	dir := repo(t, "a.sql", "-- old\n\nkeep\n@@ -1 +1 @@\n")
	write(t, dir, "a.sql", "++ new\n\nkeep\n@@ -1 +1 @@")
	same(t, "diff", body(one(t, dir, "a.sql")), `delete 1 0 -- old *
add 0 1 ++ new *
context 2 2 
context 3 3 keep
delete 4 0 @@ -1 +1 @@ *
add 0 4 @@ -1 +1 @@ *
note 0 0 No newline at end of file`)
}

func TestHunksKeepTheirPlaces(t *testing.T) {
	var lines []string
	for i := 1; i <= 40; i++ {
		lines = append(lines, fmt.Sprint(i))
	}
	dir := repo(t, "a.txt", strings.Join(lines, "\n")+"\n")
	lines[1], lines[30] = "two", "thirty-one"
	write(t, dir, "a.txt", strings.Join(lines, "\n")+"\n")
	f := one(t, dir, "a.txt")
	if len(f.Hunks) != 2 || !strings.HasPrefix(f.Hunks[1].Header, "@@ -28,7 +28,7 @@") {
		t.Fatalf("hunks: %+v", f.Hunks)
	}
	if got := f.Hunks[1].Lines[4]; got != (DiffLine{Kind: Add, New: 31, Text: "thirty-one", Uncommitted: true}) {
		t.Errorf("the changed line: %+v", got)
	}
}

func TestLargeDiffsAreCutShort(t *testing.T) {
	dir := repo(t, "tracked.txt", "a\n", "long.txt", "a\n")
	many := strings.Repeat("line\n", MaxLines+10)
	write(t, dir, "tracked.txt", many)
	write(t, dir, "new.txt", many)
	write(t, dir, "long.txt", strings.Repeat("é", 200_000)+"\nnext\n")
	for _, p := range []string{"tracked.txt", "new.txt"} {
		f := one(t, dir, p)
		if n := len(f.Hunks[0].Lines); !f.Truncated || n != MaxLines {
			t.Errorf("%s: cut %v at %d lines", p, f.Truncated, n)
		}
	}
	f := one(t, dir, "long.txt")
	l := f.Hunks[0].Lines
	if len(l) != 3 || !strings.HasSuffix(l[1].Text, "…") || len(l[1].Text) > maxLineBytes+10 || l[2].Text != "next" {
		t.Errorf("a long line: %d lines", len(l))
	}
}

func TestALinkShowsWhereItPointsNotWhatIsThere(t *testing.T) {
	dir := repo(t, "a.txt", "a\n")
	outside := filepath.Join(t.TempDir(), "secret")
	write(t, filepath.Dir(outside), "secret", "password\n")
	if err := os.Symlink(outside, filepath.Join(dir, "link")); err != nil {
		t.Skip(err)
	}
	same(t, "link", body(one(t, dir, "link")), "add 0 1 "+outside+" *")
}

// Committed and not, in one file: each line says which it is.
func TestWhatIsNotCommittedIsMarked(t *testing.T) {
	dir := repo(t, "a.txt", "1\n2\n3\n4\n5\n6\n", "undone.txt", "u\n", "back.txt", "b\n", "old.txt", strings.Repeat("stays\n", 20))
	run(t, dir, "switch", "-q", "-c", "feature")
	write(t, dir, "a.txt", "1\nTWO\n3\n4\n5\n6\nseven\n")
	write(t, dir, "undone.txt", "changed\n")
	write(t, dir, "mine.txt", "m\n")
	write(t, dir, "done.txt", "d\n")
	run(t, dir, "rm", "-q", "back.txt")
	run(t, dir, "mv", "old.txt", "moved.txt")
	commit(t, dir)
	// Two is changed again, 4 removed and 8 added; the committed seven moves.
	write(t, dir, "a.txt", "1\n2!\n3\n5\n6\nseven\neight\n")
	write(t, dir, "undone.txt", "u\n")
	write(t, dir, "back.txt", "b\n")
	write(t, dir, "moved.txt", strings.Repeat("stays\n", 20)+"and more\n")
	if err := os.Remove(filepath.Join(dir, "mine.txt")); err != nil {
		t.Fatal(err)
	}

	same(t, "files", summary(list1(t, dir)), `modified a.txt +3 -2 *
added back.txt +1 -0 new *
added done.txt +1 -0
reverted mine.txt +0 -0 *
renamed moved.txt +1 -0 from old.txt *
reverted undone.txt +0 -0 *`)
	// 2 went in a commit, though what replaces it isn't committed.
	same(t, "lines", body(one(t, dir, "a.txt")), `context 1 1 1
delete 2 0 2
add 0 2 2! *
context 3 3 3
delete 4 0 4 *
context 5 4 5
context 6 5 6
add 0 6 seven
add 0 7 eight *`)
	same(t, "committed", body(one(t, dir, "done.txt")), "add 0 1 d")
	if got := body(one(t, dir, "moved.txt")); !strings.HasSuffix(got, "add 0 21 and more *") {
		t.Errorf("renamed, then changed:\n%s", got)
	}
	if f := one(t, dir, "undone.txt"); f.Status != Reverted || len(f.Hunks) != 0 {
		t.Errorf("undone: %+v", f)
	}
}

func TestWorktreesListAndTargetAnotherWorktree(t *testing.T) {
	dir := repo(t, "a.txt", "main\n")
	// Single worktree omits Worktrees.
	if d := list1(t, dir); len(d.Worktrees) != 0 {
		t.Fatalf("single worktree listed: %+v", d.Worktrees)
	}

	wtDir := filepath.Join(t.TempDir(), "wt-feat")
	run(t, dir, "worktree", "add", "-b", "feat-wt", wtDir)
	write(t, wtDir, "a.txt", "committed\n")
	commit(t, wtDir)
	write(t, wtDir, "b.txt", "wip\n")

	// Asking from the main worktree lists both with main first (Current: true).
	d := list1(t, dir)
	if len(d.Worktrees) != 2 || !d.Worktrees[0].Current || d.Worktrees[0].Branch != "main" || d.Worktrees[1].Branch != "feat-wt" {
		t.Fatalf("worktrees: %+v", d.Worktrees)
	}

	// Targeting the sibling worktree compares feat-wt against main and marks b.txt uncommitted.
	other, err := FilesAt(context.Background(), dir, wtDir)
	if err != nil {
		t.Fatal(err)
	}
	if other.Branch != "feat-wt" || other.Base != "main" || len(other.Worktrees) != 2 || !other.Worktrees[0].Current {
		t.Fatalf("other diff header: branch=%q base=%q wts=%+v", other.Branch, other.Base, other.Worktrees)
	}
	same(t, "other files", summary(other), "modified a.txt +1 -1\nadded b.txt +1 -0 new *")

	oneFile, err := OneAt(context.Background(), dir, wtDir, "a.txt")
	if err != nil {
		t.Fatal(err)
	}
	if len(oneFile.Files) != 1 || body(oneFile.Files[0]) != "delete 1 0 main\nadd 0 1 committed" {
		t.Fatalf("other file hunks: %+v", oneFile.Files)
	}

	// Rejects paths that aren't a worktree of this repo.
	if _, err := FilesAt(context.Background(), dir, t.TempDir()); !errors.Is(err, ErrNoWorktree) {
		t.Errorf("non-worktree: got %v, want ErrNoWorktree", err)
	}
}
