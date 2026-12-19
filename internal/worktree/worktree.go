// Package worktree makes and removes the git worktrees sessions start in.
//
// acmd makes a worktree itself, for any harness: a new branch acmd/<name>
// from the folder's current commit, checked out in <base>/<repo>/<name>,
// beside the repo in <repo>.worktrees/<name>, or inside it in
// <repo>/.worktrees/<name> (see Parent).
// The session starts in it, at the same place in the repo as the folder it
// was asked for. Removing one never forces: a worktree with changes stays,
// and its branch is always kept.
package worktree

import (
	"cmp"
	"context"
	"errors"
	"fmt"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
	"time"
)

// Beside and Inside are places a repo's worktrees go instead of a base
// folder: next to the repo, or in it. State is acmd's own folder, which a
// fan-out can ask for when the worktrees.folder setting says somewhere else.
const (
	Beside = "beside"
	Inside = "inside"
	State  = "state"
)

// insideFolder is the folder inside a repo its worktrees go in (Inside).
const insideFolder = ".worktrees"

// Parent is the folder a worktree of the repo at root goes in: for Beside,
// <repo>.worktrees next to it; for Inside, its .worktrees folder; else a
// folder named after the repo inside base.
func Parent(root, base string) string {
	switch base {
	case Beside:
		return filepath.Join(filepath.Dir(root), filepath.Base(root)+".worktrees")
	case Inside:
		return filepath.Join(root, insideFolder)
	}
	return filepath.Join(base, Slug(filepath.Base(root)))
}

// BranchPrefix starts the name of every branch acmd makes.
const BranchPrefix = "acmd/"

// gitTimeout bounds each git command.
const gitTimeout = 30 * time.Second

// Worktree is one acmd made.
type Worktree struct {
	// Path is the worktree's own folder, and Dir the folder the session
	// starts in: Path, or the same place inside it as the folder asked for.
	Path, Dir string
	// Branch is the branch it has checked out (acmd/<name>).
	Branch string
}

// ErrNotRepo is why a worktree can't be made from a folder.
var ErrNotRepo = errors.New("isn't in a git repository")

// ErrChanged is why a worktree stays: it has changes git would lose.
var ErrChanged = errors.New("has changes that aren't committed")

// Add makes a worktree of the repo dir is in, on a new branch named after
// name, in Parent(repo, base). A name already taken there, as a folder or a
// branch, gets the next number: fix-login, fix-login-2. Inside the repo, git
// is told to ignore its .worktrees folder, so the repo's own checkout
// doesn't list them.
func Add(ctx context.Context, dir, base, name string) (*Worktree, error) {
	root, err := git(ctx, dir, "rev-parse", "--show-toplevel")
	if err != nil {
		return nil, fmt.Errorf("%s %w, so a worktree can't be made from it", dir, ErrNotRepo)
	}
	rel, err := filepath.Rel(root, resolve(dir))
	if err != nil || strings.HasPrefix(rel, "..") {
		rel = "."
	}
	parent := Parent(root, base)
	if err := os.MkdirAll(parent, 0o750); err != nil {
		return nil, err
	}
	if base == Inside {
		if err := ignoreInside(ctx, root); err != nil {
			return nil, err
		}
	}
	slug := cmp.Or(Slug(name), "session")
	for n := 1; ; n++ {
		leaf := slug
		if n > 1 {
			leaf += "-" + strconv.Itoa(n)
		}
		path, branch := filepath.Join(parent, leaf), BranchPrefix+leaf
		if _, err := os.Lstat(path); err == nil {
			continue
		}
		if _, err := git(ctx, root, "rev-parse", "--verify", "--quiet", "refs/heads/"+branch); err == nil {
			continue
		}
		if _, err := git(ctx, root, "worktree", "add", "--quiet", "-b", branch, path, "HEAD"); err != nil {
			return nil, err
		}
		return &Worktree{Path: path, Dir: filepath.Join(path, rel), Branch: branch}, nil
	}
}

// Remove removes the worktree at path, never forcing: one with changes or
// files git doesn't track stays, with ErrChanged. Its branch is kept. One
// that's already gone is pruned from its repo, when that can be found.
func Remove(ctx context.Context, path string) error {
	common, err := git(ctx, path, "rev-parse", "--path-format=absolute", "--git-common-dir")
	if err != nil {
		if _, statErr := os.Stat(path); errors.Is(statErr, os.ErrNotExist) {
			return nil // gone: its repo prunes it on its next worktree command
		}
		return err
	}
	_, err = git(ctx, filepath.Dir(common), "worktree", "remove", path)
	if err != nil && strings.Contains(err.Error(), "--force") {
		return fmt.Errorf("the worktree %s %w, so it stays", path, ErrChanged)
	}
	return err
}

// Discard removes a worktree acmd just made, that nothing ran in, and its
// branch: forced, as nothing of yours is in it.
func Discard(ctx context.Context, w *Worktree) error {
	common, err := git(ctx, w.Path, "rev-parse", "--path-format=absolute", "--git-common-dir")
	if err != nil {
		return err
	}
	repo := filepath.Dir(common)
	if _, err := git(ctx, repo, "worktree", "remove", "--force", w.Path); err != nil {
		return err
	}
	_, err = git(ctx, repo, "branch", "-D", w.Branch)
	return err
}

var unsafe = regexp.MustCompile(`[^a-z0-9]+`)

// Slug is s as a folder and branch name: lowercase letters, digits and
// dashes, at most 40 long; "" when nothing is left.
func Slug(s string) string {
	slug := strings.Trim(unsafe.ReplaceAllString(strings.ToLower(s), "-"), "-")
	if len(slug) > 40 {
		slug = strings.Trim(slug[:40], "-")
	}
	return slug
}

// resolve is p with its symlinks followed, as git reports paths
// (/tmp is /private/tmp on macOS).
func resolve(p string) string {
	if r, err := filepath.EvalSymlinks(p); err == nil {
		return r
	}
	return p
}

// git runs git in dir and returns its output, trimmed. Its error carries
// what git said.
func git(ctx context.Context, dir string, args ...string) (string, error) {
	ctx, cancel := context.WithTimeout(ctx, gitTimeout)
	defer cancel()
	c := exec.CommandContext(ctx, "git", append([]string{"-C", dir}, args...)...) // #nosec G204 -- fixed git subcommands
	c.Env = WithoutGitVars(os.Environ())
	out, err := c.CombinedOutput()
	if err != nil {
		msg := strings.TrimSpace(string(out))
		if msg == "" {
			msg = err.Error()
		}
		return "", fmt.Errorf("git %s: %s", args[0], msg)
	}
	return strings.TrimSpace(string(out)), nil
}

// WithoutGitVars drops GIT_DIR and the like, which would point git at another
// repo (as in a git hook) instead of the folder it's asked about.
func WithoutGitVars(env []string) []string {
	var out []string
	for _, kv := range env {
		if len(kv) < 4 || !strings.EqualFold(kv[:4], "GIT_") {
			out = append(out, kv)
		}
	}
	return out
}

// ignoreInside adds the .worktrees folder to the repo's info/exclude, once:
// git's own ignore list for that clone, so nothing is committed.
func ignoreInside(ctx context.Context, root string) error {
	common, err := git(ctx, root, "rev-parse", "--path-format=absolute", "--git-common-dir")
	if err != nil {
		return err
	}
	exclude := filepath.Join(common, "info", "exclude")
	line := "/" + insideFolder + "/"
	b, err := os.ReadFile(exclude) // #nosec G304 -- the repo's own exclude file
	if err != nil && !errors.Is(err, os.ErrNotExist) {
		return err
	}
	for _, l := range strings.Split(string(b), "\n") {
		if strings.TrimSpace(l) == line {
			return nil
		}
	}
	if err := os.MkdirAll(filepath.Dir(exclude), 0o750); err != nil {
		return err
	}
	if len(b) > 0 && !strings.HasSuffix(string(b), "\n") {
		b = append(b, '\n')
	}
	b = append(b, []byte("# acmd's worktrees\n"+line+"\n")...)
	return os.WriteFile(exclude, b, 0o600) //nolint:gosec // G703: the repo's own info/exclude, from git
}
