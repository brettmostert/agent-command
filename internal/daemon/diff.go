package daemon

import (
	"cmp"
	"context"
	"errors"
	"fmt"
	"path/filepath"
	"strconv"
	"strings"
	"time"
	"unicode"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/gitdiff"
	"github.com/brettmostert/agent-command/internal/ipc"
)

// What changed in a session's folder (ipc.OpSessionDiff), and asking its
// agent about it (ipc.OpSessionExplain).

// diffSession is the session a diff is asked of.
func (d *Daemon) diffSession(ctx context.Context, id string) (*core.Session, error) {
	s, err := d.sessionByID(ctx, id)
	if err != nil {
		return nil, err
	}
	if s.OnHost() {
		return nil, &codedError{code: ipc.CodeNotSupported,
			err: invalid("%s runs on %s: ask for it there, with its host", nameOf(s), s.Host)}
	}
	if s.Cwd == "" {
		return nil, invalid("%s has no folder", nameOf(s))
	}
	return s, nil
}

func (d *Daemon) diff(ctx context.Context, r ipc.DiffRequest) (ipc.Diff, error) {
	s, err := d.diffSession(ctx, r.ID)
	if err != nil {
		return ipc.Diff{}, err
	}
	var g *gitdiff.Diff
	if r.Path == "" {
		g, err = gitdiff.FilesAt(ctx, s.Cwd, r.Worktree)
	} else {
		g, err = gitdiff.OneAt(ctx, s.Cwd, r.Worktree, r.Path)
	}
	if err != nil {
		return ipc.Diff{}, diffError(err)
	}
	g.Clean()
	return ipc.Diff{ID: s.ID, Diff: *g}, nil
}

// diffError marks why a folder can't have a diff, which isn't a fault.
func diffError(err error) error {
	if errors.Is(err, gitdiff.ErrNotRepo) {
		return &codedError{code: ipc.CodeNotSupported, err: err}
	}
	if errors.Is(err, gitdiff.ErrNoWorktree) {
		return invalid("%s", err)
	}
	return err
}

// explain types a prompt about a change into the session's agent.
func (d *Daemon) explain(ctx context.Context, r ipc.ExplainRequest) error {
	s, err := d.diffSession(ctx, r.ID)
	if err != nil {
		return err
	}
	if r.Path == "" {
		return badRequest("explain needs a file")
	}
	size := 0
	for _, l := range r.Lines {
		size += len(l.Text) + 2
	}
	if size > ipc.ExplainMax {
		return invalid("that's too much to send at once: select fewer lines, or explain the whole file")
	}
	if err := d.mayExplain(s); err != nil {
		return err // before git runs
	}
	g, err := gitdiff.OneAt(ctx, s.Cwd, r.Worktree, r.Path)
	if err != nil {
		return diffError(err)
	}
	if len(g.Files) == 0 {
		return invalid("%s has no changes any more", r.Path)
	}
	keys := promptKeys(explainPrompt(s.Cwd, r, g))
	for i, k := range keys {
		if i > 0 {
			time.Sleep(pasteEnterDelay)
		}
		// Looked at again before each: Return on a permission that has just
		// come up would allow it.
		if s, err = d.sessionByID(ctx, r.ID); err != nil {
			return err
		}
		if err := d.mayExplain(s); err != nil {
			return err
		}
		if err := d.sendToHost(s.ID, k); err != nil {
			return fmt.Errorf("couldn't reach the session: %w", err)
		}
	}
	return nil
}

// mayExplain is why s can't be asked now, or nil.
func (d *Daemon) mayExplain(s *core.Session) error {
	switch {
	case s.HarnessKind == core.HarnessTerminal:
		return &codedError{code: ipc.CodeNotSupported, err: invalid("%s is a terminal: it has no agent to ask", nameOf(s))}
	case s.Stopped() || s.Status == core.StatusArchived:
		return &codedError{code: ipc.CodeNotRunning, err: invalid("%s isn't running: resume it first", nameOf(s))}
	case s.Status == core.StatusWaiting:
		return invalid("%s is waiting for your answer: answer it first", nameOf(s))
	case s.Status == core.StatusStarting || d.holdingPrompt(s.ID) || s.ClaudeSessionID == "" && !s.IsAntigravity():
		return invalid("%s is still starting: try again when it's ready", nameOf(s))
	}
	return nil
}

// explainPrompt is what the agent is asked. It's the same from every client.
func explainPrompt(cwd string, r ipc.ExplainRequest, g *gitdiff.Diff) string {
	// The path as the agent's own tools take it, from its folder; when viewing
	// another worktree, use the full path and mention its worktree/branch.
	otherWorktree := isOtherWorktree(g)
	path := r.Path
	if otherWorktree && g.Root != "" {
		path = filepath.ToSlash(filepath.Join(g.Root, filepath.FromSlash(r.Path)))
	} else if dir, err := filepath.EvalSymlinks(cwd); err == nil {
		if rel, err := filepath.Rel(dir, filepath.Join(g.Root, filepath.FromSlash(r.Path))); err == nil {
			path = filepath.ToSlash(rel)
		}
	}
	if strings.ContainsFunc(path, unicode.IsControl) {
		path = strconv.Quote(path)
	}
	against := whichChange(r.Lines, g)
	if otherWorktree {
		label := cmp.Or(g.Branch, filepath.Base(g.Root))
		against = fmt.Sprintf("in worktree %s, %s", label, against)
	}
	const ask = "Say what it does and why. Don't change any files."
	if len(r.Lines) == 0 {
		if g.Files[0].Untracked {
			against += "; git doesn't track the file yet"
		}
		return fmt.Sprintf("Explain the changes in %s (%s). Read the diff first. %s", path, against, ask)
	}
	var b strings.Builder
	for _, l := range r.Lines {
		mark := " "
		switch l.Kind {
		case gitdiff.Add:
			mark = "+"
		case gitdiff.Delete:
			mark = "-"
		case gitdiff.Note:
			mark = `\ `
		}
		b.WriteString(mark + strings.TrimRight(l.Text, "\r\n") + "\n")
	}
	fence := "```"
	for strings.Contains(b.String(), fence) {
		fence += "`"
	}
	return fmt.Sprintf("Explain this change in %s%s (%s):\n\n%sdiff\n%s%s\n\n%s", path, lineRange(r.Lines), against, fence, b.String(), fence, ask)
}

// whichChange says what the change is since, and whether it's committed: some
// lines, or with none, all of g's file.
func whichChange(lines []gitdiff.DiffLine, g *gitdiff.Diff) string {
	f, since := g.Files[0], "since this branch left "+g.Base
	if f.Status == gitdiff.Reverted {
		return "what isn't committed yet undoes what the commits " + since + " did"
	}
	if len(lines) == 0 {
		for _, h := range f.Hunks {
			lines = append(lines, h.Lines...)
		}
	}
	var committed, uncommitted bool
	for _, l := range lines {
		if l.Kind == gitdiff.Add || l.Kind == gitdiff.Delete {
			committed, uncommitted = committed || !l.Uncommitted, uncommitted || l.Uncommitted
		}
	}
	switch {
	case g.Base == "HEAD" || g.Base == "" || f.Untracked || uncommitted && !committed:
		return "not committed yet"
	case uncommitted || !committed && f.Uncommitted: // or a file with no lines to show
		return since + ", with some of it not committed yet"
	}
	return "committed " + since
}

// lineRange says which lines they are: ", lines 4-9", by their numbers in the
// file now, or for removed lines alone, as it was.
func lineRange(lines []gitdiff.DiffLine) string {
	span := func(number func(gitdiff.DiffLine) int) (first, last int) {
		for _, l := range lines {
			if n := number(l); n > 0 {
				first, last = cmp.Or(first, n), n
			}
		}
		return first, last
	}
	was := ""
	first, last := span(func(l gitdiff.DiffLine) int { return l.New })
	if first == 0 {
		was = "removed "
		first, last = span(func(l gitdiff.DiffLine) int { return l.Old })
	}
	switch first {
	case 0:
		return ""
	case last:
		return fmt.Sprintf(", %sline %d", was, first)
	}
	return fmt.Sprintf(", %slines %d-%d", was, first, last)
}

func isOtherWorktree(g *gitdiff.Diff) bool {
	if g == nil || g.Root == "" || len(g.Worktrees) == 0 {
		return false
	}
	root := g.Root
	if r, err := filepath.EvalSymlinks(root); err == nil {
		root = filepath.Clean(r)
	}
	for _, w := range g.Worktrees {
		if !w.Current {
			continue
		}
		wp := w.Path
		if r, err := filepath.EvalSymlinks(wp); err == nil {
			wp = filepath.Clean(r)
		}
		return wp != root
	}
	return false
}
