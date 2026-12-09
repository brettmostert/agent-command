package store

import (
	"context"
	"database/sql"
	"encoding/json"
	"errors"
	"fmt"
	"strings"
	"time"

	"github.com/brettmostert/agent-command/internal/core"
)

// ErrDuplicateWorkspace: a live workspace has that name.
var ErrDuplicateWorkspace = errors.New("a workspace with that name already exists")

const workspaceCols = `id, name, description, path, links, sort_key, created_at, archived_at, worktree_setup`

// CreateWorkspace adds a workspace after the others. Its name must be
// unique among the live ones.
func (s *Store) CreateWorkspace(ctx context.Context, w *core.Workspace) error {
	w.Name = strings.TrimSpace(w.Name)
	if w.Name == "" {
		return errors.New("workspace name is empty")
	}
	w.ID, w.CreatedAt = NewID(), s.now().UTC()
	links, err := linksJSON(w.Links)
	if err != nil {
		return err
	}
	return s.inTx(ctx, func(tx *sql.Tx) error {
		var maxKey int
		if err := tx.QueryRowContext(ctx, `SELECT coalesce(max(sort_key), 0) FROM workspaces`).Scan(&maxKey); err != nil {
			return err
		}
		w.SortKey = maxKey + 10
		_, err := tx.ExecContext(ctx, `INSERT INTO workspaces (`+workspaceCols+`) VALUES (?,?,?,?,?,?,?,?,?)`,
			w.ID, w.Name, w.Description, w.Path, links, w.SortKey, ms(w.CreatedAt), 0, w.WorktreeSetup)
		return mapWorkspaceUnique(err)
	})
}

// UpdateWorkspace saves a workspace's name, description, path, links and
// worktree setup command.
func (s *Store) UpdateWorkspace(ctx context.Context, w *core.Workspace) error {
	w.Name = strings.TrimSpace(w.Name)
	if w.Name == "" {
		return errors.New("workspace name is empty")
	}
	links, err := linksJSON(w.Links)
	if err != nil {
		return err
	}
	return s.execWorkspace(ctx, `UPDATE workspaces SET name = ?, description = ?, path = ?, links = ?, worktree_setup = ? WHERE id = ?`,
		w.Name, w.Description, w.Path, links, w.WorktreeSetup, w.ID)
}

// NameDefaultWorkspace names the default workspace name when it has none yet,
// as it hasn't on its first start. A live workspace with that name already
// leaves it as it is.
func (s *Store) NameDefaultWorkspace(ctx context.Context, name string) error {
	_, err := s.q.ExecContext(ctx, `UPDATE workspaces SET name = ? WHERE id = ? AND name = ''
		AND NOT EXISTS (SELECT 1 FROM workspaces WHERE lower(name) = lower(?) AND archived_at = 0)`,
		strings.TrimSpace(name), core.DefaultWorkspace, strings.TrimSpace(name))
	return err
}

// Workspace returns a workspace by id.
func (s *Store) Workspace(ctx context.Context, id string) (*core.Workspace, error) {
	return scanWorkspace(s.q.QueryRowContext(ctx, `SELECT `+workspaceCols+` FROM workspaces WHERE id = ?`, id))
}

// Workspaces lists workspaces in display order.
func (s *Store) Workspaces(ctx context.Context, includeArchived bool) ([]*core.Workspace, error) {
	q := `SELECT ` + workspaceCols + ` FROM workspaces`
	if !includeArchived {
		q += ` WHERE archived_at = 0`
	}
	rows, err := s.q.QueryContext(ctx, q+` ORDER BY sort_key, created_at`)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []*core.Workspace
	for rows.Next() {
		w, err := scanWorkspace(rows)
		if err != nil {
			return nil, err
		}
		out = append(out, w)
	}
	return out, rows.Err()
}

// SetWorkspaceArchived archives a workspace at at, or (zero) unarchives it.
// What's in it is the caller's.
func (s *Store) SetWorkspaceArchived(ctx context.Context, id string, at time.Time) error {
	return s.execWorkspace(ctx, `UPDATE workspaces SET archived_at = ? WHERE id = ?`, ms(at), id)
}

// SetWorkspaceSortKey moves a workspace in the display order.
func (s *Store) SetWorkspaceSortKey(ctx context.Context, id string, key int) error {
	return s.execWorkspace(ctx, `UPDATE workspaces SET sort_key = ? WHERE id = ?`, key, id)
}

// DeleteWorkspace removes a workspace with nothing in it. The default
// workspace stays.
func (s *Store) DeleteWorkspace(ctx context.Context, id string) error {
	if id == core.DefaultWorkspace {
		return errors.New("the default workspace can't be deleted")
	}
	empty, err := s.WorkspaceIsEmpty(ctx, id)
	if err != nil {
		return err
	}
	if !empty {
		return fmt.Errorf("workspace %s isn't empty", id)
	}
	return s.exec1(ctx, `DELETE FROM workspaces WHERE id = ?`, id)
}

// WorkspaceIsEmpty says whether no group and no session, archived or not, is
// in workspace id.
func (s *Store) WorkspaceIsEmpty(ctx context.Context, id string) (bool, error) {
	var n int
	err := s.q.QueryRowContext(ctx, `SELECT (SELECT count(*) FROM sessions WHERE workspace_id = ?)
		+ (SELECT count(*) FROM groups WHERE workspace_id = ?)`, id, id).Scan(&n)
	return n == 0, err
}

// SetGroupWorkspace puts groups ids in workspace ws, and every session in
// them, archived or not: a session is in its group's workspace.
func (s *Store) SetGroupWorkspace(ctx context.Context, ws string, ids ...string) error {
	return s.inTx(ctx, func(tx *sql.Tx) error {
		if err := workspaceExists(ctx, tx, ws); err != nil {
			return err
		}
		for _, id := range ids {
			if _, err := tx.ExecContext(ctx, `UPDATE groups SET workspace_id = ? WHERE id = ?`, ws, id); err != nil {
				return mapUnique(err)
			}
			if _, err := tx.ExecContext(ctx, `UPDATE sessions SET workspace_id = ? WHERE group_id = ?`, ws, id); err != nil {
				return err
			}
		}
		return nil
	})
}

func (s *Store) execWorkspace(ctx context.Context, q string, args ...any) error {
	return s.inTx(ctx, func(tx *sql.Tx) error {
		res, err := tx.ExecContext(ctx, q, args...)
		if err != nil {
			return mapWorkspaceUnique(err)
		}
		if n, _ := res.RowsAffected(); n == 0 {
			return ErrNotFound
		}
		return nil
	})
}

func workspaceExists(ctx context.Context, tx *sql.Tx, id string) error {
	var one int
	err := tx.QueryRowContext(ctx, `SELECT 1 FROM workspaces WHERE id = ?`, id).Scan(&one)
	if errors.Is(err, sql.ErrNoRows) {
		return fmt.Errorf("workspace %s: %w", id, ErrNotFound)
	}
	return err
}

// workspaceOf is the workspace a session or group goes in: group's, when
// it's in one, else ws, else the default.
func workspaceOf(ctx context.Context, tx *sql.Tx, group, ws string) (string, error) {
	if group != "" {
		err := tx.QueryRowContext(ctx, `SELECT workspace_id FROM groups WHERE id = ?`, group).Scan(&ws)
		if errors.Is(err, sql.ErrNoRows) {
			return "", fmt.Errorf("group %s: %w", group, ErrNotFound)
		}
		return ws, err
	}
	if ws == "" {
		return core.DefaultWorkspace, nil
	}
	return ws, workspaceExists(ctx, tx, ws)
}

func mapWorkspaceUnique(err error) error {
	if err != nil && strings.Contains(err.Error(), "UNIQUE constraint failed") {
		return ErrDuplicateWorkspace
	}
	return err
}

func linksJSON(links []core.Link) (string, error) {
	if links == nil {
		links = []core.Link{}
	}
	b, err := json.Marshal(links)
	return string(b), err
}

func scanWorkspace(row scanner) (*core.Workspace, error) {
	var (
		w                   core.Workspace
		links               string
		created, archivedAt int64
	)
	err := row.Scan(&w.ID, &w.Name, &w.Description, &w.Path, &links, &w.SortKey, &created, &archivedAt, &w.WorktreeSetup)
	if errors.Is(err, sql.ErrNoRows) {
		return nil, ErrNotFound
	}
	if err != nil {
		return nil, err
	}
	if err := json.Unmarshal([]byte(links), &w.Links); err != nil {
		return nil, fmt.Errorf("workspace %s links: %w", w.ID, err)
	}
	if len(w.Links) == 0 {
		w.Links = nil
	}
	w.CreatedAt, w.ArchivedAt = fromMS(created), fromMS(archivedAt)
	return &w, nil
}
