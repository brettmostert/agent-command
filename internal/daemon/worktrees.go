package daemon

import (
	"cmp"
	"context"
	"errors"
	"fmt"
	"path/filepath"
	"strings"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/worktree"
)

// Worktrees: acmd makes a session's git worktree itself, for any harness,
// before the session starts, and removes it when the session is deleted,
// unless it has changes. Its branch is always kept. A new worktree's setup
// command runs in the session before its agent starts.

// worktreesBase is where new worktrees go: worktrees.folder, or a folder in
// acmd's state folder.
func (d *Daemon) worktreesBase(folder string) string {
	if f := strings.TrimSpace(cmp.Or(folder, d.config().Worktrees.Folder)); f != "" {
		return expandHome(f)
	}
	return filepath.Join(d.cfg.Paths.StateDir, "worktrees")
}

// worktreeSetup is the setup command for a new worktree of a session started
// in group (or no group, in workspace ws): its folder's, else the folder it's
// inside's, else its workspace's, else worktrees.setup. "" is none.
func (d *Daemon) worktreeSetup(ctx context.Context, group, ws string) string {
	d.mu.Lock()
	defer d.mu.Unlock()
	for id, n := group, 0; id != "" && n < 2; n++ {
		g, err := d.store.Group(ctx, id)
		if err != nil {
			break
		}
		if g.Path != "" && g.WorktreeSetup != "" {
			return g.WorktreeSetup
		}
		id = g.ParentID
	}
	if w, err := d.store.Workspace(ctx, cmp.Or(d.workspaceOfGroup(ctx, group, ws), core.DefaultWorkspace)); err == nil && w.WorktreeSetup != "" {
		return w.WorktreeSetup
	}
	return strings.TrimSpace(d.config().Worktrees.Setup)
}

// dropWorktree removes a deleted session's worktree. One with changes stays:
// the note says so, and where it is. d.mu is held.
func (d *Daemon) dropWorktree(ctx context.Context, s *core.Session) string {
	if s.Worktree == "" || s.Host != "" {
		return ""
	}
	err := worktree.Remove(ctx, s.Worktree)
	switch {
	case err == nil:
		return ""
	case errors.Is(err, worktree.ErrChanged):
		d.cfg.Log.Printf("worktree: kept %s: it has changes", s.Worktree)
		return fmt.Sprintf("Kept its worktree %s: it has changes that aren't committed.", s.Worktree)
	default:
		d.cfg.Log.Printf("worktree: couldn't remove %s: %v", s.Worktree, err)
		return fmt.Sprintf("Couldn't remove its worktree %s: %s", s.Worktree, sentence(err))
	}
}
