package daemon

import (
	"context"
	"io"
	"log"
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/brettmostert/agent-command/internal/config"
	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
)

// workspaceIn is workspace id in snap, or nil.
func workspaceIn(snap ipc.Snapshot, id string) *ipc.Workspace {
	for _, w := range snap.Workspaces {
		if w.ID == id && w.Host == "" {
			return w
		}
	}
	return nil
}

func groupIn(snap ipc.Snapshot, id string) *ipc.Group {
	for _, g := range snap.Groups {
		if g.ID == id && g.Host == "" {
			return g
		}
	}
	return nil
}

func newWorkspace(t *testing.T, c *ipc.Conn, m ipc.Mutation) ipc.Workspace {
	t.Helper()
	m.Kind = ipc.MutWorkspaceCreate
	var w ipc.Workspace
	must(t, c.Call(ipc.OpMutate, m, &w))
	return w
}

// Every host has a default workspace, named after it, that holds what has no
// other. It can be renamed, never archived.
func TestTheDefaultWorkspace(t *testing.T) {
	p := testPaths(t)
	start(t, p)
	c := dial(t, p)
	ids := seedHosted(t, p, "a")
	snap := snapshot(t, c)
	def := workspaceIn(snap, core.DefaultWorkspace)
	if def == nil || !def.Default || def.Name != hostName() || def.Type != ipc.EntityWorkspace {
		t.Fatalf("default = %+v", def)
	}
	if s := byClaude(snap, "a"); s.WorkspaceID != core.DefaultWorkspace {
		t.Errorf("a new session is in %q", s.WorkspaceID)
	}
	var g ipc.Group
	must(t, c.Call(ipc.OpMutate, ipc.Mutation{Kind: ipc.MutGroupCreate, Text: "G"}, &g))
	if g.WorkspaceID != core.DefaultWorkspace {
		t.Errorf("a new group is in %q", g.WorkspaceID)
	}
	err := c.Call(ipc.OpMutate, ipc.Mutation{Kind: ipc.MutWorkspaceArchive, WorkspaceID: core.DefaultWorkspace}, nil)
	if !hasCode(err, ipc.CodeInvalid) {
		t.Errorf("archiving the default: %v", err)
	}
	mutate(t, c, ipc.Mutation{Kind: ipc.MutWorkspaceEdit, WorkspaceID: core.DefaultWorkspace, Text: "Home"})
	if w := workspaceIn(snapshot(t, c), core.DefaultWorkspace); w.Name != "Home" || !w.Default {
		t.Errorf("renamed default = %+v", w)
	}
	_ = ids
}

// A workspace has a name, a description, links and a path, made if it's
// missing. Names are unique among the live ones; links need a URL.
func TestCreatingAndEditingAWorkspace(t *testing.T) {
	p := testPaths(t)
	start(t, p)
	c := dial(t, p)
	path := filepath.Join(t.TempDir(), "clients")
	w := newWorkspace(t, c, ipc.Mutation{Text: " Clients ", Description: "Client work", Path: path,
		Links: []core.Link{{Name: "Docs", URL: "https://example.com/docs"}, {}, {URL: " https://github.com/x/y "}}})
	if w.Name != "Clients" || w.Path != path || w.Default || len(w.Links) != 2 || w.Links[1].URL != "https://github.com/x/y" {
		t.Errorf("made %+v", w)
	}
	if _, err := os.Stat(path); err != nil {
		t.Errorf("its path wasn't made: %v", err)
	}
	for _, bad := range []ipc.Mutation{
		{Kind: ipc.MutWorkspaceCreate, Text: "clients"},
		{Kind: ipc.MutWorkspaceCreate, Text: " "},
		{Kind: ipc.MutWorkspaceCreate, Text: "X", Links: []core.Link{{Name: "Docs"}}},
		{Kind: ipc.MutWorkspaceCreate, Text: "Y", Links: []core.Link{{URL: "example.com"}}},
		{Kind: ipc.MutWorkspaceCreate, Text: "Z", Path: "relative"},
	} {
		if err := c.Call(ipc.OpMutate, bad, nil); err == nil {
			t.Errorf("%+v was taken", bad)
		}
	}
	mutate(t, c, ipc.Mutation{Kind: ipc.MutWorkspaceEdit, WorkspaceID: w.ID, Text: "Customers"})
	got := workspaceIn(snapshot(t, c), w.ID)
	if got.Name != "Customers" || got.Path != "" || got.Description != "" || len(got.Links) != 0 {
		t.Errorf("an edit sets every field: %+v", got)
	}
	if err := c.Call(ipc.OpMutate, ipc.Mutation{Kind: ipc.MutWorkspaceEdit, WorkspaceID: "nope", Text: "x"}, nil); !hasCode(err, ipc.CodeNotFound) {
		t.Errorf("editing a missing one: %v", err)
	}

	// Reordering names a neighbor.
	other := newWorkspace(t, c, ipc.Mutation{Text: "Personal"})
	mutate(t, c, ipc.Mutation{Kind: ipc.MutWorkspaceMove, WorkspaceID: other.ID, Before: core.DefaultWorkspace})
	if ws := snapshot(t, c).Workspaces; ws[0].ID != other.ID {
		t.Errorf("order = %s %s %s", ws[0].Name, ws[1].Name, ws[2].Name)
	}
}

// Groups and sessions go in a workspace, and move between them within their
// host: a session in a group is always in its group's workspace.
func TestMovingBetweenWorkspaces(t *testing.T) {
	p := testPaths(t)
	start(t, p)
	c := dial(t, p)
	ids := seedHosted(t, p, "a", "b")
	w := newWorkspace(t, c, ipc.Mutation{Text: "Work"})

	var g, kid ipc.Group
	must(t, c.Call(ipc.OpMutate, ipc.Mutation{Kind: ipc.MutGroupCreate, Text: "API", WorkspaceID: w.ID}, &g))
	must(t, c.Call(ipc.OpMutate, ipc.Mutation{Kind: ipc.MutGroupCreate, Text: "Kid", ParentID: g.ID, WorkspaceID: core.DefaultWorkspace}, &kid))
	if g.WorkspaceID != w.ID || kid.WorkspaceID != w.ID {
		t.Errorf("groups in %q and %q: a child is in its parent's", g.WorkspaceID, kid.WorkspaceID)
	}

	// Into a group: its workspace. Into another workspace's No group.
	mutate(t, c, ipc.Mutation{Kind: ipc.MutMove, Targets: ipc.Here(ids[0]), GroupID: kid.ID})
	mutate(t, c, ipc.Mutation{Kind: ipc.MutMove, Targets: ipc.Here(ids[1]), WorkspaceID: w.ID})
	snap := snapshot(t, c)
	if a, b := byClaude(snap, "a"), byClaude(snap, "b"); a.WorkspaceID != w.ID || b.WorkspaceID != w.ID || b.GroupID != "" {
		t.Errorf("a in %q, b in %q (group %q)", a.WorkspaceID, b.WorkspaceID, b.GroupID)
	}
	// Out of its group, with no workspace named, it stays in its own.
	mutate(t, c, ipc.Mutation{Kind: ipc.MutMove, Targets: ipc.Here(ids[0])})
	if a := byClaude(snapshot(t, c), "a"); a.GroupID != "" || a.WorkspaceID != w.ID {
		t.Errorf("out of its group: %+v", a)
	}
	mutate(t, c, ipc.Mutation{Kind: ipc.MutMove, Targets: ipc.Here(ids[0]), GroupID: kid.ID})

	// A group moves to the top of another workspace with what's in it; a
	// child leaves its parent.
	mutate(t, c, ipc.Mutation{Kind: ipc.MutGroupWorkspace, GroupID: kid.ID, WorkspaceID: core.DefaultWorkspace})
	snap = snapshot(t, c)
	if k := groupIn(snap, kid.ID); k.WorkspaceID != core.DefaultWorkspace || k.Parent != "" {
		t.Errorf("moved kid = %+v", k)
	}
	if a := byClaude(snap, "a"); a.WorkspaceID != core.DefaultWorkspace {
		t.Errorf("its session stayed in %q", a.WorkspaceID)
	}
	mutate(t, c, ipc.Mutation{Kind: ipc.MutGroupNest, GroupID: kid.ID, ParentID: ""})
	if err := c.Call(ipc.OpMutate, ipc.Mutation{Kind: ipc.MutGroupNest, GroupID: kid.ID, ParentID: g.ID}, nil); !hasCode(err, ipc.CodeInvalid) {
		t.Errorf("nesting into a group in another workspace: %v", err)
	}
	mutate(t, c, ipc.Mutation{Kind: ipc.MutGroupWorkspace, GroupID: g.ID, WorkspaceID: core.DefaultWorkspace})
	if gg := groupIn(snapshot(t, c), g.ID); gg.WorkspaceID != core.DefaultWorkspace {
		t.Errorf("API in %q", gg.WorkspaceID)
	}

	// A workspace that's archived or missing takes nothing.
	for _, bad := range []ipc.Mutation{
		{Kind: ipc.MutGroupWorkspace, GroupID: g.ID, WorkspaceID: "nope"},
		{Kind: ipc.MutGroupWorkspace, GroupID: g.ID},
		{Kind: ipc.MutGroupCreate, Text: "X", WorkspaceID: "nope"},
		{Kind: ipc.MutMove, Targets: ipc.Here(ids[1]), WorkspaceID: "nope"},
	} {
		if err := c.Call(ipc.OpMutate, bad, nil); err == nil {
			t.Errorf("%s into %q was taken", bad.Kind, bad.WorkspaceID)
		}
	}
	// Names are unique within a workspace, not across them.
	var same ipc.Group
	must(t, c.Call(ipc.OpMutate, ipc.Mutation{Kind: ipc.MutGroupCreate, Text: "API", WorkspaceID: w.ID}, &same))
	if err := c.Call(ipc.OpMutate, ipc.Mutation{Kind: ipc.MutGroupWorkspace, GroupID: same.ID, WorkspaceID: core.DefaultWorkspace}, nil); !hasCode(err, ipc.CodeConflict) {
		t.Errorf("a second API in the default: %v", err)
	}
	// Reordering stays among the workspace's own top-level groups.
	var g2 ipc.Group
	must(t, c.Call(ipc.OpMutate, ipc.Mutation{Kind: ipc.MutGroupCreate, Text: "Web", WorkspaceID: w.ID}, &g2))
	mutate(t, c, ipc.Mutation{Kind: ipc.MutGroupMove, GroupID: g2.ID, Before: same.ID})
	if err := c.Call(ipc.OpMutate, ipc.Mutation{Kind: ipc.MutGroupMove, GroupID: g2.ID, Before: g.ID}, nil); err == nil {
		t.Error("moved next to a group in another workspace")
	}
}

// A new session starts in its workspace; with no folder of its own, a
// group's or folder's, at the workspace's path.
func TestNewSessionsInAWorkspace(t *testing.T) {
	sessionsHere(t)
	p := testPaths(t)
	start(t, p, func(c *Config) { c.Hosts = &fakeHosts{paths: p} })
	c := dial(t, p)
	path := filepath.Join(t.TempDir(), "work")
	w := newWorkspace(t, c, ipc.Mutation{Text: "Work", Path: path})
	must(t, os.RemoveAll(path))

	var s ipc.Session
	must(t, c.Call(ipc.OpNew, ipc.NewRequest{HarnessKind: core.HarnessTerminal, WorkspaceID: w.ID}, &s))
	if s.WorkspaceID != w.ID || s.Cwd != path || s.GroupID != "" {
		t.Errorf("new in Work: %+v", s)
	}
	if _, err := os.Stat(path); err != nil {
		t.Errorf("the workspace's path wasn't made again: %v", err)
	}
	var g ipc.Group
	must(t, c.Call(ipc.OpMutate, ipc.Mutation{Kind: ipc.MutGroupCreate, Text: "G", WorkspaceID: w.ID}, &g))
	must(t, c.Call(ipc.OpNew, ipc.NewRequest{HarnessKind: core.HarnessTerminal, GroupID: g.ID, WorkspaceID: core.DefaultWorkspace}, &s))
	if s.WorkspaceID != w.ID || s.Cwd != path {
		t.Errorf("new in its group: %+v", s)
	}
	if err := c.Call(ipc.OpNew, ipc.NewRequest{HarnessKind: core.HarnessTerminal, WorkspaceID: core.DefaultWorkspace}, &s); err == nil {
		t.Error("a session with no folder at all started")
	}
	mutate(t, c, ipc.Mutation{Kind: ipc.MutWorkspaceArchive, WorkspaceID: w.ID})
	if err := c.Call(ipc.OpNew, ipc.NewRequest{HarnessKind: core.HarnessTerminal, WorkspaceID: w.ID, Cwd: t.TempDir()}, &s); !hasCode(err, ipc.CodeInvalid) {
		t.Errorf("a session in an archived workspace: %v", err)
	}
}

// Archiving a workspace archives what's in it; unarchiving brings back what
// was archived with it, and its sessions if asked. The archive keeps their
// workspace, and unarchiving one thing in it brings it back.
func TestArchivingAWorkspace(t *testing.T) {
	p := testPaths(t)
	start(t, p)
	c := dial(t, p)
	ids := seedHosted(t, p, "a", "b", "early", "home")
	w := newWorkspace(t, c, ipc.Mutation{Text: "Work"})
	var g, early ipc.Group
	must(t, c.Call(ipc.OpMutate, ipc.Mutation{Kind: ipc.MutGroupCreate, Text: "API", WorkspaceID: w.ID}, &g))
	must(t, c.Call(ipc.OpMutate, ipc.Mutation{Kind: ipc.MutGroupCreate, Text: "Old", WorkspaceID: w.ID}, &early))
	mutate(t, c, ipc.Mutation{Kind: ipc.MutMove, Targets: ipc.Here(ids[0]), GroupID: g.ID})
	mutate(t, c, ipc.Mutation{Kind: ipc.MutMove, Targets: ipc.Here(ids[1]), WorkspaceID: w.ID})
	mutate(t, c, ipc.Mutation{Kind: ipc.MutMove, Targets: ipc.Here(ids[2]), GroupID: early.ID})
	mutate(t, c, ipc.Mutation{Kind: ipc.MutGroupArchive, GroupID: early.ID}) // before the workspace
	time.Sleep(5 * time.Millisecond)

	mutate(t, c, ipc.Mutation{Kind: ipc.MutWorkspaceArchive, WorkspaceID: w.ID})
	snap := snapshot(t, c)
	if ws := workspaceIn(snap, w.ID); ws.ArchivedAt.IsZero() {
		t.Error("the workspace isn't archived")
	}
	if !groupArchived(t, c, g.ID) || archivedCount(t, c, "a", "b", "early") != 3 || archivedCount(t, c, "home") != 0 {
		t.Error("archiving a workspace didn't take all of it, or took more")
	}
	if a := byClaude(snap, "a"); a.WorkspaceID != w.ID || a.GroupID != g.ID {
		t.Errorf("the archive lost its place: %+v", a)
	}
	// Its name is free while it's archived.
	other := newWorkspace(t, c, ipc.Mutation{Text: "work"})
	err := c.Call(ipc.OpMutate, ipc.Mutation{Kind: ipc.MutWorkspaceUnarchive, WorkspaceID: w.ID}, nil)
	if !hasCode(err, ipc.CodeConflict) {
		t.Fatalf("unarchive over a live name: %v", err)
	}
	mutate(t, c, ipc.Mutation{Kind: ipc.MutWorkspaceUnarchive, WorkspaceID: w.ID, Text: "Work 2", Flag: true})
	snap = snapshot(t, c)
	if ws := workspaceIn(snap, w.ID); !ws.ArchivedAt.IsZero() || ws.Name != "Work 2" {
		t.Errorf("unarchived %+v", ws)
	}
	if groupArchived(t, c, g.ID) || !groupArchived(t, c, early.ID) {
		t.Error("only the groups archived with it come back")
	}
	if archivedCount(t, c, "a", "b") != 0 || archivedCount(t, c, "early") != 1 {
		t.Error("only the sessions archived with it come back")
	}

	// Unarchiving a session or group whose workspace is archived brings the
	// workspace back; with another workspace named, it goes there instead.
	mutate(t, c, ipc.Mutation{Kind: ipc.MutWorkspaceArchive, WorkspaceID: w.ID})
	mutate(t, c, ipc.Mutation{Kind: ipc.MutUnarchive, Targets: ipc.Here(ids[1])})
	if ws := workspaceIn(snapshot(t, c), w.ID); !ws.ArchivedAt.IsZero() {
		t.Error("unarchiving its session left the workspace archived")
	}
	mutate(t, c, ipc.Mutation{Kind: ipc.MutWorkspaceArchive, WorkspaceID: w.ID})
	mutate(t, c, ipc.Mutation{Kind: ipc.MutUnarchive, Targets: ipc.Here(ids[0]), WorkspaceID: other.ID})
	snap = snapshot(t, c)
	if a := byClaude(snap, "a"); a.WorkspaceID != other.ID || a.GroupID != "" || a.Status == core.StatusArchived {
		t.Errorf("unarchived into another workspace: %+v", a)
	}
	if ws := workspaceIn(snap, w.ID); ws.ArchivedAt.IsZero() {
		t.Error("unarchiving into another workspace brought the old one back")
	}
	mutate(t, c, ipc.Mutation{Kind: ipc.MutGroupUnarchive, GroupID: early.ID, WorkspaceID: other.ID, Flag: true})
	snap = snapshot(t, c)
	if e := groupIn(snap, early.ID); e.WorkspaceID != other.ID || !e.ArchivedAt.IsZero() || byClaude(snap, "early").WorkspaceID != other.ID {
		t.Errorf("group unarchived into another workspace: %+v", e)
	}
	mutate(t, c, ipc.Mutation{Kind: ipc.MutGroupUnarchive, GroupID: g.ID})
	if ws := workspaceIn(snapshot(t, c), w.ID); !ws.ArchivedAt.IsZero() {
		t.Error("unarchiving its group left the workspace archived")
	}
}

// An archived workspace goes once nothing is left in it: with its last
// session's purge, by clearing the archive, or by workspace.purge.
func TestAnArchivedWorkspaceGoesWithItsArchive(t *testing.T) {
	p := testPaths(t)
	start(t, p)
	c := dial(t, p)
	ids := seedHosted(t, p, "a")
	w := newWorkspace(t, c, ipc.Mutation{Text: "Work"})
	mutate(t, c, ipc.Mutation{Kind: ipc.MutMove, Targets: ipc.Here(ids[0]), WorkspaceID: w.ID})
	mutate(t, c, ipc.Mutation{Kind: ipc.MutWorkspaceArchive, WorkspaceID: w.ID})
	if err := c.Call(ipc.OpMutate, ipc.Mutation{Kind: ipc.MutWorkspacePurge, WorkspaceID: w.ID}, nil); !hasCode(err, ipc.CodeInvalid) {
		t.Errorf("purged with a session in its archive: %v", err)
	}
	mutate(t, c, ipc.Mutation{Kind: ipc.MutPurge, Targets: ipc.Here(ids[0])})
	if workspaceIn(snapshot(t, c), w.ID) != nil {
		t.Error("the workspace stayed after its last session's purge")
	}

	empty := newWorkspace(t, c, ipc.Mutation{Text: "Empty"})
	if err := c.Call(ipc.OpMutate, ipc.Mutation{Kind: ipc.MutWorkspacePurge, WorkspaceID: empty.ID}, nil); !hasCode(err, ipc.CodeInvalid) {
		t.Errorf("purged a live workspace: %v", err)
	}
	mutate(t, c, ipc.Mutation{Kind: ipc.MutWorkspaceArchive, WorkspaceID: empty.ID})
	mutate(t, c, ipc.Mutation{Kind: ipc.MutWorkspacePurge, WorkspaceID: empty.ID})
	if workspaceIn(snapshot(t, c), empty.ID) != nil {
		t.Error("workspace.purge left it")
	}
}

// Clearing the archive deletes workspaces archived long enough ago with
// nothing left in them, and leaves the rest.
func TestClearingTheArchiveClearsWorkspaces(t *testing.T) {
	d, clock, _ := notifyDaemon(t, config.Default().Notify)
	d.cfg.Log = log.New(io.Discard, "", 0)
	d.cfg.ConfigFile = filepath.Join(t.TempDir(), "config.toml")
	*clock = time.Now()
	st := d.store
	ctx := context.Background()
	at := clock.Add(-15 * 24 * time.Hour)
	workspace := func(name string, archived bool) string {
		t.Helper()
		w := &core.Workspace{Name: name}
		must(t, st.CreateWorkspace(ctx, w))
		if archived {
			must(t, st.SetWorkspaceArchived(ctx, w.ID, at))
		}
		return w.ID
	}
	old, used, live, fresh := workspace("Old", true), workspace("Used", true), workspace("Live", false), workspace("Fresh", false)
	must(t, st.SetWorkspaceArchived(ctx, fresh, clock.Add(-time.Hour)))
	must(t, st.CreateSession(ctx, &core.Session{ID: "s", WorkspaceID: used, Cwd: "/w", Status: core.StatusPaused}))

	d.clearArchive(ctx)
	for id, want := range map[string]bool{old: false, used: true, live: true, fresh: true, core.DefaultWorkspace: true} {
		if _, err := st.Workspace(ctx, id); (err == nil) != want {
			t.Errorf("%s there = %v, want %v", id, err == nil, want)
		}
	}
}

// A job's schedule group is in the job's workspace; an archived one sends its
// runs to the default.
func TestAJobsWorkspace(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	w := &core.Workspace{Name: "Work"}
	must(t, d.store.CreateWorkspace(ctx, w))
	j := folderJob(t.TempDir())
	j.WorkspaceID = w.ID
	saved := mustSave(t, d, j)
	if saved.WorkspaceID != w.ID || saved.GroupID != "" {
		t.Errorf("saved in %q, group %q", saved.WorkspaceID, saved.GroupID)
	}
	g, err := d.store.JobGroup(ctx, saved.ID)
	must(t, err)
	if g.WorkspaceID != w.ID {
		t.Errorf("its schedule group is in %q", g.WorkspaceID)
	}
	j.ID, j.WorkspaceID = saved.ID, "nope"
	if _, err := d.saveJob(ctx, j); err == nil {
		t.Error("a job was saved in a missing workspace")
	}
	must(t, d.archiveWorkspace(ctx, w.ID))
	d.mu.Lock()
	g, err = d.scheduleGroup(ctx, d.store, saved, saved.WorkspaceID, "")
	d.mu.Unlock()
	must(t, err)
	if g.WorkspaceID != core.DefaultWorkspace || !g.ArchivedAt.IsZero() {
		t.Errorf("a run's group in an archived workspace: %+v", g)
	}
}
