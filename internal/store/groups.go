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

// Errors for group rules.
var (
	ErrDuplicateName = errors.New("a group with that name already exists")
	ErrEmptyName     = errors.New("group name is empty")
)

const groupCols = `id, name, color, sort_key, created_at, archived_at, path, parent_id, job_id, workspace_id, worktree_setup, fanout`

// CreateGroup adds a group to workspace ws ("" the default). An empty color
// is the next of the theme's colors (core.ThemeColors); new groups sort
// after existing ones. Names are unique among a workspace's live groups.
func (s *Store) CreateGroup(ctx context.Context, ws, name, color string) (*core.Group, error) {
	name = strings.TrimSpace(name)
	if name == "" {
		return nil, ErrEmptyName
	}
	g := &core.Group{ID: NewID(), Name: name, Color: color, CreatedAt: s.now().UTC()}
	err := s.inTx(ctx, func(tx *sql.Tx) error {
		var err error
		if g.WorkspaceID, err = workspaceOf(ctx, tx, "", ws); err != nil {
			return err
		}
		var count, maxKey int
		if err := tx.QueryRowContext(ctx, `SELECT count(*), coalesce(max(sort_key), 0) FROM groups`).Scan(&count, &maxKey); err != nil {
			return err
		}
		if g.Color == "" {
			g.Color = core.ThemeColors[count%len(core.ThemeColors)]
		}
		g.SortKey = maxKey + 10
		_, err = tx.ExecContext(ctx, `INSERT INTO groups (`+groupCols+`) VALUES (?,?,?,?,?,?,?,?,?,?,?,?)`,
			g.ID, g.Name, g.Color, g.SortKey, ms(g.CreatedAt), 0, "", "", "", g.WorkspaceID, "", "")
		return mapUnique(err)
	})
	if err != nil {
		return nil, err
	}
	return g, nil
}

// CreateScheduleGroup adds job jobID's schedule group, named after the job,
// inside parent ("" the top of workspace ws), after parent's other groups.
// Its name needn't be unique.
func (s *Store) CreateScheduleGroup(ctx context.Context, jobID, name, color, ws, parent string) (*core.Group, error) {
	return s.createInside(ctx, &core.Group{Name: name, Color: color, ParentID: parent, JobID: jobID}, ws)
}

// CreateFanOut adds a fan-out group inside parent ("" the top of workspace
// ws), after parent's other groups. Its name is unique among the
// workspace's live groups, as any group's is.
func (s *Store) CreateFanOut(ctx context.Context, name, color, ws, parent string, f core.FanOut) (*core.Group, error) {
	return s.createInside(ctx, &core.Group{Name: name, Color: color, ParentID: parent, FanOut: &f}, ws)
}

// createInside adds g, a schedule group or a fan-out, inside g.ParentID
// ("" the top of workspace ws), after its other groups. An empty color is
// the next of the theme's.
func (s *Store) createInside(ctx context.Context, g *core.Group, ws string) (*core.Group, error) {
	g.Name = strings.TrimSpace(g.Name)
	if g.Name == "" {
		return nil, ErrEmptyName
	}
	fanout, err := fanOutJSON(g.FanOut)
	if err != nil {
		return nil, err
	}
	g.ID, g.CreatedAt = NewID(), s.now().UTC()
	err = s.inTx(ctx, func(tx *sql.Tx) error {
		var err error
		if g.WorkspaceID, err = workspaceOf(ctx, tx, g.ParentID, ws); err != nil {
			return err
		}
		var count, maxKey int
		if err := tx.QueryRowContext(ctx, `SELECT count(*), coalesce(max(CASE WHEN parent_id = ? AND workspace_id = ? THEN sort_key END), 0) FROM groups`,
			g.ParentID, g.WorkspaceID).Scan(&count, &maxKey); err != nil {
			return err
		}
		if g.Color == "" {
			g.Color = core.ThemeColors[count%len(core.ThemeColors)]
		}
		g.SortKey = maxKey + 10
		_, err = tx.ExecContext(ctx, `INSERT INTO groups (`+groupCols+`) VALUES (?,?,?,?,?,?,?,?,?,?,?,?)`,
			g.ID, g.Name, g.Color, g.SortKey, ms(g.CreatedAt), 0, "", g.ParentID, g.JobID, g.WorkspaceID, "", fanout)
		return mapUnique(err)
	})
	if err != nil {
		return nil, err
	}
	return g, nil
}

// SetFanOut changes what fan-out id keeps: its runs, as they change.
func (s *Store) SetFanOut(ctx context.Context, id string, f core.FanOut) error {
	fanout, err := fanOutJSON(&f)
	if err != nil {
		return err
	}
	res, err := s.q.ExecContext(ctx, `UPDATE groups SET fanout = ? WHERE id = ? AND fanout != ''`, fanout, id)
	if err != nil {
		return err
	}
	if n, _ := res.RowsAffected(); n == 0 {
		return ErrNotFound
	}
	return nil
}

// fanOutJSON is f as the fanout column keeps it: "" for no fan-out.
func fanOutJSON(f *core.FanOut) (string, error) {
	if f == nil {
		return "", nil
	}
	b, err := json.Marshal(f)
	return string(b), err
}

// JobGroup is job jobID's schedule group, live or archived.
func (s *Store) JobGroup(ctx context.Context, jobID string) (*core.Group, error) {
	return scanGroup(s.q.QueryRowContext(ctx, `SELECT `+groupCols+` FROM groups WHERE job_id = ? AND job_id != ''
		ORDER BY archived_at = 0 DESC, created_at DESC LIMIT 1`, jobID))
}

// ReleaseJobGroup makes a deleted job's schedule group a plain group. Archive
// it first: its name may be another live group's.
func (s *Store) ReleaseJobGroup(ctx context.Context, jobID string) error {
	_, err := s.q.ExecContext(ctx, `UPDATE groups SET job_id = '' WHERE job_id = ? AND job_id != ''`, jobID)
	return err
}

// Group returns a group by id.
func (s *Store) Group(ctx context.Context, id string) (*core.Group, error) {
	return scanGroup(s.q.QueryRowContext(ctx, `SELECT `+groupCols+` FROM groups WHERE id = ?`, id))
}

// GroupByName finds a non-archived group by name in workspace ws,
// case-insensitively.
func (s *Store) GroupByName(ctx context.Context, ws, name string) (*core.Group, error) {
	return scanGroup(s.q.QueryRowContext(ctx, `SELECT `+groupCols+` FROM groups
		WHERE workspace_id = ? AND lower(name) = lower(?) AND archived_at = 0`, ws, strings.TrimSpace(name)))
}

// Groups lists groups in display order (sort_key).
func (s *Store) Groups(ctx context.Context, includeArchived bool) ([]*core.Group, error) {
	q := `SELECT ` + groupCols + ` FROM groups`
	if !includeArchived {
		q += ` WHERE archived_at = 0`
	}
	rows, err := s.q.QueryContext(ctx, q+` ORDER BY sort_key, created_at`)
	if err != nil {
		return nil, err
	}
	defer rows.Close()
	var out []*core.Group
	for rows.Next() {
		g, err := scanGroup(rows)
		if err != nil {
			return nil, err
		}
		out = append(out, g)
	}
	return out, rows.Err()
}

// RenameGroup renames a group.
func (s *Store) RenameGroup(ctx context.Context, id, name string) error {
	name = strings.TrimSpace(name)
	if name == "" {
		return ErrEmptyName
	}
	return s.updateGroup(ctx, id, `UPDATE groups SET name = ? WHERE id = ?`, name, id)
}

// SetGroupColor changes a group's color.
func (s *Store) SetGroupColor(ctx context.Context, id, color string) error {
	return s.exec1(ctx, `UPDATE groups SET color = ? WHERE id = ?`, color, id)
}

// SetGroupPath makes a group a folder with path, or ("") a group again.
// Making sure the path exists is the caller's job: it's on the group's host.
func (s *Store) SetGroupPath(ctx context.Context, id, path string) error {
	return s.updateGroup(ctx, id, `UPDATE groups SET path = ? WHERE id = ?`, path, id)
}

// SetGroupSetup sets a folder's worktree setup command ("" for none).
func (s *Store) SetGroupSetup(ctx context.Context, id, command string) error {
	return s.updateGroup(ctx, id, `UPDATE groups SET worktree_setup = ? WHERE id = ?`, command, id)
}

// SetGroupParent puts a group inside parent ("" is the top), at sortKey
// among its siblings. The rules (two levels, no cycles) are the caller's.
func (s *Store) SetGroupParent(ctx context.Context, id, parent string, sortKey int) error {
	return s.updateGroup(ctx, id, `UPDATE groups SET parent_id = ?, sort_key = ? WHERE id = ?`, parent, sortKey, id)
}

// SetGroupSortKey moves a group in the display order.
func (s *Store) SetGroupSortKey(ctx context.Context, id string, key int) error {
	return s.updateGroup(ctx, id, `UPDATE groups SET sort_key = ? WHERE id = ?`, key, id)
}

// DeleteGroup removes a group. Its sessions are left in no group: archiving
// them first is the caller's job (it involves stopping them).
func (s *Store) DeleteGroup(ctx context.Context, id string) error {
	return s.inTx(ctx, func(tx *sql.Tx) error {
		if err := groupExists(ctx, tx, id); err != nil {
			return err
		}
		if _, err := tx.ExecContext(ctx, `UPDATE sessions SET group_id = NULL WHERE group_id = ?`, id); err != nil {
			return err
		}
		_, err := tx.ExecContext(ctx, `DELETE FROM groups WHERE id = ?`, id)
		return err
	})
}

// SetGroupArchived archives or unarchives a group. Archiving the group's
// sessions is the caller's job (it involves stopping them).
func (s *Store) SetGroupArchived(ctx context.Context, id string, archived bool) error {
	var at time.Time
	if archived {
		at = s.now()
	}
	return s.SetGroupArchivedAt(ctx, id, at)
}

// SetGroupArchivedAt archives a group at at, or (zero) unarchives it.
func (s *Store) SetGroupArchivedAt(ctx context.Context, id string, at time.Time) error {
	return s.updateGroup(ctx, id, `UPDATE groups SET archived_at = ? WHERE id = ?`, ms(at), id)
}

func (s *Store) updateGroup(ctx context.Context, id, q string, args ...any) error {
	return s.inTx(ctx, func(tx *sql.Tx) error {
		if err := groupExists(ctx, tx, id); err != nil {
			return err
		}
		_, err := tx.ExecContext(ctx, q, args...)
		return mapUnique(err)
	})
}

func (s *Store) exec1(ctx context.Context, q string, args ...any) error {
	res, err := s.q.ExecContext(ctx, q, args...)
	if err != nil {
		return err
	}
	if n, _ := res.RowsAffected(); n == 0 {
		return ErrNotFound
	}
	return nil
}

func groupExists(ctx context.Context, tx *sql.Tx, id string) error {
	var one int
	err := tx.QueryRowContext(ctx, `SELECT 1 FROM groups WHERE id = ?`, id).Scan(&one)
	if errors.Is(err, sql.ErrNoRows) {
		return ErrNotFound
	}
	return err
}

func liveGroupExists(ctx context.Context, tx *sql.Tx, id string) error {
	var archived int64
	err := tx.QueryRowContext(ctx, `SELECT archived_at FROM groups WHERE id = ?`, id).Scan(&archived)
	if errors.Is(err, sql.ErrNoRows) {
		return fmt.Errorf("group %s: %w", id, ErrNotFound)
	}
	if err != nil {
		return err
	}
	if archived != 0 {
		return fmt.Errorf("group %s is archived", id)
	}
	return nil
}

func mapUnique(err error) error {
	if err != nil && strings.Contains(err.Error(), "UNIQUE constraint failed") {
		return ErrDuplicateName
	}
	return err
}

func scanGroup(row scanner) (*core.Group, error) {
	var (
		g                   core.Group
		created, archivedAt int64
		fanout              string
	)
	err := row.Scan(&g.ID, &g.Name, &g.Color, &g.SortKey, &created, &archivedAt, &g.Path, &g.ParentID, &g.JobID, &g.WorkspaceID, &g.WorktreeSetup, &fanout)
	if errors.Is(err, sql.ErrNoRows) {
		return nil, ErrNotFound
	}
	if err != nil {
		return nil, err
	}
	g.CreatedAt, g.ArchivedAt = fromMS(created), fromMS(archivedAt)
	if fanout != "" {
		g.FanOut = &core.FanOut{}
		if err := json.Unmarshal([]byte(fanout), g.FanOut); err != nil {
			return nil, fmt.Errorf("group %s: fan-out: %w", g.ID, err)
		}
	}
	return &g, nil
}

// GroupIsEmpty says whether no session and no group is in group id.
func (s *Store) GroupIsEmpty(ctx context.Context, id string) (bool, error) {
	var n int
	err := s.q.QueryRowContext(ctx, `SELECT (SELECT count(*) FROM sessions WHERE group_id = ?)
		+ (SELECT count(*) FROM groups WHERE parent_id = ?)`, id, id).Scan(&n)
	return n == 0, err
}
