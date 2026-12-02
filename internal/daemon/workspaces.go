package daemon

import (
	"context"
	"errors"
	"fmt"
	"net/url"
	"os"
	"slices"
	"sort"
	"strings"
	"time"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/store"
)

// Workspaces: the top level, above groups and folders. Every host has a
// default workspace (core.DefaultWorkspace), named after the host, which
// can't be archived. Every group and session is in one workspace: a session
// in a group is in its group's. A workspace is archived as a group is, with
// everything in it, and there's no deleting one: an archived workspace goes
// with the archive once nothing is left in it.

// nameDefaultWorkspace names the default workspace after this machine, the
// first time the daemon starts with it.
func (d *Daemon) nameDefaultWorkspace(ctx context.Context) {
	if err := d.store.NameDefaultWorkspace(ctx, hostName()); err != nil {
		d.cfg.Log.Printf("workspaces: naming the default: %v", err)
	}
}

// hostName is this machine's short host name ("studio", not
// "studio.local").
func hostName() string {
	name, err := os.Hostname()
	if err != nil || strings.TrimSpace(name) == "" {
		return "Local"
	}
	name, _, _ = strings.Cut(name, ".")
	return name
}

// workspaceErr gives a store error about a workspace its code.
func workspaceErr(err error) error {
	switch {
	case errors.Is(err, store.ErrDuplicateWorkspace):
		return &codedError{code: ipc.CodeConflict, err: err}
	case err != nil && strings.Contains(err.Error(), "workspace name is empty"):
		return invalid("a workspace needs a name")
	}
	return err
}

// liveWorkspace is workspace id when it's there and not archived.
func liveWorkspace(ctx context.Context, st *store.Store, id string) (*core.Workspace, error) {
	w, err := st.Workspace(ctx, id)
	if errors.Is(err, store.ErrNotFound) {
		return nil, &codedError{code: ipc.CodeNotFound, err: fmt.Errorf("there's no workspace %s", id)}
	}
	if err != nil {
		return nil, err
	}
	if !w.ArchivedAt.IsZero() {
		return nil, invalid("the workspace %q is archived: unarchive it first", w.Name)
	}
	return w, nil
}

// checkLinks tidies a workspace's links: each needs a URL with a scheme, and
// may have a name. A link with neither is dropped.
func checkLinks(links []core.Link) ([]core.Link, error) {
	var out []core.Link
	for _, l := range links {
		l.Name, l.URL = strings.TrimSpace(l.Name), strings.TrimSpace(l.URL)
		if l.Name == "" && l.URL == "" {
			continue
		}
		if l.URL == "" {
			return nil, invalid("the link %q has no URL", l.Name)
		}
		u, err := url.Parse(l.URL)
		if err != nil || u.Scheme == "" || u.Host == "" && u.Opaque == "" && u.Path == "" {
			return nil, invalid("%q isn't a URL: give its scheme too, as in https://example.com", l.URL)
		}
		out = append(out, l)
	}
	return out, nil
}

// workspaceFields checks a workspace's fields from m: its path is made if
// it's missing, as a folder's is.
func workspaceFields(m ipc.Mutation, w *core.Workspace) error {
	links, err := checkLinks(m.Links)
	if err != nil {
		return err
	}
	w.Name, w.Description, w.Links = strings.TrimSpace(m.Text), strings.TrimSpace(m.Description), links
	if w.Name == "" {
		return invalid("a workspace needs a name")
	}
	w.Path = ""
	if strings.TrimSpace(m.Path) != "" {
		if w.Path, err = makeFolder(strings.TrimSpace(m.Path)); err != nil {
			return err
		}
	}
	return nil
}

// createWorkspace makes a workspace, after the others.
func (d *Daemon) createWorkspace(ctx context.Context, m ipc.Mutation) (*ipc.Workspace, error) {
	w := &core.Workspace{}
	if err := workspaceFields(m, w); err != nil {
		return nil, err
	}
	if err := d.store.CreateWorkspace(ctx, w); err != nil {
		return nil, workspaceErr(err)
	}
	return ipc.WorkspaceOf(w), nil
}

// editWorkspace sets a workspace's name, description, path and links, all
// of them.
func (d *Daemon) editWorkspace(ctx context.Context, m ipc.Mutation) error {
	w, err := d.store.Workspace(ctx, m.WorkspaceID)
	if err != nil {
		return err
	}
	if err := workspaceFields(m, w); err != nil {
		return err
	}
	return workspaceErr(d.store.UpdateWorkspace(ctx, w))
}

// archiveWorkspace archives a workspace, its groups and its sessions, all or
// nothing, then stops its sessions' processes. The default stays.
func (d *Daemon) archiveWorkspace(ctx context.Context, id string) error {
	w, err := d.store.Workspace(ctx, id)
	if err != nil {
		return err
	}
	if w.IsDefault() {
		return invalid("the default workspace can't be archived")
	}
	if !w.ArchivedAt.IsZero() {
		return nil
	}
	at := d.cfg.Now()
	var archived []*core.Session
	err = d.store.WithTx(ctx, func(st *store.Store) error {
		groups, err := st.Groups(ctx, false)
		if err != nil {
			return err
		}
		for _, g := range groups {
			if g.WorkspaceID == id {
				if err := st.SetGroupArchivedAt(ctx, g.ID, at); err != nil {
					return err
				}
			}
		}
		sessions, err := st.Sessions(ctx, false)
		if err != nil {
			return err
		}
		for _, s := range sessions {
			if s.WorkspaceID != id || s.Status == core.StatusArchived {
				continue
			}
			if err := d.recordArchived(ctx, st, s); err != nil {
				return err
			}
			archived = append(archived, s)
		}
		return st.SetWorkspaceArchived(ctx, id, at)
	})
	if err != nil {
		return err
	}
	for _, s := range archived {
		d.stopHost(s)
	}
	return nil
}

// unarchiveWorkspace brings a workspace back, with the groups archived with
// it; with sessions, its sessions archived with it too, as paused. With a
// name, it comes back under that name: for when another workspace has taken
// its own. All or nothing.
func (d *Daemon) unarchiveWorkspace(ctx context.Context, id string, sessions bool, name string) error {
	return d.store.WithTx(ctx, func(st *store.Store) error {
		w, err := st.Workspace(ctx, id)
		if err != nil {
			return err
		}
		if strings.TrimSpace(name) != "" {
			w.Name = name
			if err := st.UpdateWorkspace(ctx, w); err != nil {
				return workspaceErr(err)
			}
		}
		if w.ArchivedAt.IsZero() {
			return nil
		}
		since := w.ArchivedAt
		if err := reviveWorkspace(ctx, st, w); err != nil {
			return err
		}
		groups, err := st.Groups(ctx, true)
		if err != nil {
			return err
		}
		for _, g := range groups {
			if g.WorkspaceID == id && !g.ArchivedAt.IsZero() && !g.ArchivedAt.Before(since) {
				if err := reviveGroup(ctx, st, g); err != nil {
					return err
				}
			}
		}
		if !sessions {
			return nil
		}
		all, err := st.Sessions(ctx, true)
		if err != nil {
			return err
		}
		for _, s := range all {
			if s.WorkspaceID == id && s.Status == core.StatusArchived && !s.IsTerminal() && !s.ArchivedAt.Before(since) {
				core.Apply(s, core.Event{Kind: core.EventUnarchived, Time: d.eventTime(s)})
				if err := st.UpdateSession(ctx, s); err != nil {
					return err
				}
			}
		}
		return nil
	})
}

// reviveWorkspace unarchives w, alone.
func reviveWorkspace(ctx context.Context, st *store.Store, w *core.Workspace) error {
	err := st.SetWorkspaceArchived(ctx, w.ID, time.Time{})
	if errors.Is(err, store.ErrDuplicateWorkspace) {
		return &codedError{code: ipc.CodeConflict, err: fmt.Errorf("the workspace %q can't come back: another workspace has that name. "+
			"Unarchive it under a new name, or rename the other one first", w.Name)}
	}
	return err
}

// reviveGroup unarchives g, alone.
func reviveGroup(ctx context.Context, st *store.Store, g *core.Group) error {
	err := st.SetGroupArchived(ctx, g.ID, false)
	if errors.Is(err, store.ErrDuplicateName) {
		return &codedError{code: ipc.CodeConflict, err: fmt.Errorf("the group %q can't come back: another group in its workspace has that name. "+
			"Unarchive it under a new name, or rename the other one first", g.Name)}
	}
	return err
}

// bringBackWorkspace unarchives workspace id if it's archived, alone: what's
// unarchived in it never lands where no one sees it.
func bringBackWorkspace(ctx context.Context, st *store.Store, id string) error {
	w, err := st.Workspace(ctx, id)
	if err != nil || w.ArchivedAt.IsZero() {
		return err
	}
	return reviveWorkspace(ctx, st, w)
}

// moveWorkspace puts a workspace right after the workspace after, or right
// before the workspace before.
func (d *Daemon) moveWorkspace(ctx context.Context, id, after, before string) error {
	if (after == "") == (before == "") {
		return badRequest("workspace.move needs the workspace it goes after, or before")
	}
	all, err := d.store.Workspaces(ctx, false)
	if err != nil {
		return err
	}
	sort.SliceStable(all, func(i, j int) bool { return all[i].SortKey < all[j].SortKey })
	at := slices.IndexFunc(all, func(w *core.Workspace) bool { return w.ID == id })
	if at < 0 {
		return invalid("that workspace can't be moved")
	}
	moving := all[at]
	all = slices.Delete(all, at, at+1)
	next := slices.IndexFunc(all, func(w *core.Workspace) bool { return w.ID == after || w.ID == before })
	if next < 0 {
		return invalid("workspace %s isn't one to move next to", after+before)
	}
	if after != "" {
		next++
	}
	all = slices.Insert(all, next, moving)
	for i, w := range all {
		if w.SortKey != (i+1)*10 {
			if err := d.store.SetWorkspaceSortKey(ctx, w.ID, (i+1)*10); err != nil {
				return err
			}
		}
	}
	return nil
}

// moveGroupToWorkspace moves a group to the top of workspace ws, with the
// groups inside it and every session in them. A group inside another leaves
// it. Groups and sessions stay on their host.
func (d *Daemon) moveGroupToWorkspace(ctx context.Context, id, ws string) error {
	if ws == "" {
		return badRequest("group.workspace needs the workspace it goes to")
	}
	return d.store.WithTx(ctx, func(st *store.Store) error {
		g, err := st.Group(ctx, id)
		if err != nil {
			return err
		}
		if !g.ArchivedAt.IsZero() {
			return invalid("%q is archived: unarchive it into a workspace instead", g.Name)
		}
		if _, err := liveWorkspace(ctx, st, ws); err != nil {
			return err
		}
		if g.WorkspaceID == ws && g.ParentID == "" {
			return nil
		}
		return placeInWorkspace(ctx, st, g, ws)
	})
}

// placeInWorkspace puts g and the groups inside it at the top of workspace
// ws, with their sessions.
func placeInWorkspace(ctx context.Context, st *store.Store, g *core.Group, ws string) error {
	ids, err := family(ctx, st, g.ID)
	if err != nil {
		return err
	}
	if err := st.SetGroupParent(ctx, g.ID, "", lastKey(ctx, st, ws, "")+10); err != nil {
		return err
	}
	if err := st.SetGroupWorkspace(ctx, ws, ids...); err != nil {
		if errors.Is(err, store.ErrDuplicateName) {
			return &codedError{code: ipc.CodeConflict, err: fmt.Errorf("a group in that workspace already has the name of %q, or of a group inside it: rename one first", g.Name)}
		}
		return err
	}
	return nil
}

// workspacePath is the path of workspace id: where new sessions in it
// start when nothing closer says; "" when it has none, or is gone.
func (d *Daemon) workspacePath(ctx context.Context, id string) string {
	if id == "" {
		id = core.DefaultWorkspace
	}
	w, err := d.store.Workspace(ctx, id)
	if err != nil {
		return ""
	}
	return w.Path
}

// workspaceOfGroup is the workspace group id is in, else ws.
func (d *Daemon) workspaceOfGroup(ctx context.Context, id, ws string) string {
	if id != "" {
		if g, err := d.store.Group(ctx, id); err == nil {
			return g.WorkspaceID
		}
	}
	return ws
}

// dropWorkspaceIfEmpty deletes workspace id if it's archived and nothing is
// left in it, archived or not, and says whether it did (d.mu is held).
func (d *Daemon) dropWorkspaceIfEmpty(ctx context.Context, st *store.Store, id string) (bool, error) {
	w, err := st.Workspace(ctx, id)
	if errors.Is(err, store.ErrNotFound) {
		return false, nil
	}
	if err != nil || w.ArchivedAt.IsZero() || w.IsDefault() {
		return false, err
	}
	empty, err := st.WorkspaceIsEmpty(ctx, id)
	if err != nil || !empty {
		return false, err
	}
	return true, st.DeleteWorkspace(ctx, id)
}

// purgeWorkspace deletes an archived workspace that has nothing left in it,
// for good: what the app's Clear Archive… and acmd purge do with one.
func (d *Daemon) purgeWorkspace(ctx context.Context, id string) error {
	w, err := d.store.Workspace(ctx, id)
	if err != nil {
		return err
	}
	if w.ArchivedAt.IsZero() {
		return invalid("the workspace %q isn't archived", w.Name)
	}
	empty, err := d.store.WorkspaceIsEmpty(ctx, id)
	if err != nil {
		return err
	}
	if !empty {
		return invalid("the workspace %q still has groups or sessions in its archive", w.Name)
	}
	return d.store.DeleteWorkspace(ctx, id)
}
