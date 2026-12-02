package store

import (
	"errors"
	"testing"
	"time"

	"github.com/brettmostert/agent-command/internal/core"
)

// On its first start after 0029, everything that exists is in the default
// workspace, which has no path, and is named once the daemon names it.
func TestWorkspacesMigrationMovesEverythingIntoTheDefault(t *testing.T) {
	s, p := open(t)
	for _, q := range append(undoWorkspaces,
		`INSERT INTO groups (id, name, color, sort_key, created_at) VALUES ('g1', 'Backend', 'blue', 10, 1)`,
		`INSERT INTO sessions (id, group_id, status, created_at) VALUES ('s1', 'g1', 'done', 1), ('s2', NULL, 'archived', 1)`,
		`PRAGMA user_version = 28`,
	) {
		if _, err := s.db.Exec(q); err != nil {
			t.Fatal(q, err)
		}
	}
	must(t, s.Close())
	s2, err := Open(ctx, p)
	must(t, err)
	defer s2.Close()

	ws, err := s2.Workspaces(ctx, true)
	must(t, err)
	if len(ws) != 1 || !ws[0].IsDefault() || ws[0].Path != "" || ws[0].Name != "" {
		t.Fatalf("workspaces = %+v", ws)
	}
	must(t, s2.NameDefaultWorkspace(ctx, "studio"))
	must(t, s2.NameDefaultWorkspace(ctx, "other")) // named once: a rename by the user stays
	if w, _ := s2.Workspace(ctx, core.DefaultWorkspace); w.Name != "studio" {
		t.Errorf("default named %q", w.Name)
	}
	g, err := s2.Group(ctx, "g1")
	must(t, err)
	if g.WorkspaceID != core.DefaultWorkspace {
		t.Errorf("group in %q", g.WorkspaceID)
	}
	for _, id := range []string{"s1", "s2"} {
		if sess, _ := s2.Session(ctx, id); sess.WorkspaceID != core.DefaultWorkspace {
			t.Errorf("%s in %q", id, sess.WorkspaceID)
		}
	}
}

func TestWorkspaceStore(t *testing.T) {
	s, _ := open(t)
	w := &core.Workspace{Name: " Work ", Description: "Client work", Path: "/w",
		Links: []core.Link{{Name: "Docs", URL: "https://example.com/docs"}, {URL: "https://example.com/repo"}}}
	must(t, s.CreateWorkspace(ctx, w))
	if w.ID == "" || w.Name != "Work" || w.SortKey <= 10 {
		t.Errorf("made %+v", w)
	}
	if err := s.CreateWorkspace(ctx, &core.Workspace{Name: "work"}); !errors.Is(err, ErrDuplicateWorkspace) {
		t.Errorf("a second Work: %v", err)
	}
	if err := s.CreateWorkspace(ctx, &core.Workspace{Name: " "}); err == nil {
		t.Error("an empty name was taken")
	}
	got, err := s.Workspace(ctx, w.ID)
	must(t, err)
	if got.Description != "Client work" || len(got.Links) != 2 || got.Links[0].Name != "Docs" || got.Links[1].URL != "https://example.com/repo" {
		t.Errorf("read back %+v", got)
	}
	got.Name, got.Links, got.Path = "Clients", nil, ""
	must(t, s.UpdateWorkspace(ctx, got))
	if again, _ := s.Workspace(ctx, w.ID); again.Name != "Clients" || again.Links != nil || again.Path != "" {
		t.Errorf("edited %+v", again)
	}
	if err := s.UpdateWorkspace(ctx, &core.Workspace{ID: "nope", Name: "x"}); !errors.Is(err, ErrNotFound) {
		t.Errorf("edit a missing one: %v", err)
	}

	// Groups and sessions go in a workspace; in a group, the group's.
	g, err := s.CreateGroup(ctx, w.ID, "Backend", "")
	must(t, err)
	if g.WorkspaceID != w.ID {
		t.Errorf("group in %q", g.WorkspaceID)
	}
	other, err := s.CreateGroup(ctx, "", "Backend", "")
	if err != nil {
		t.Errorf("the same name in another workspace: %v", err)
	}
	if _, err := s.CreateGroup(ctx, w.ID, "backend", ""); !errors.Is(err, ErrDuplicateName) {
		t.Errorf("the same name in the same workspace: %v", err)
	}
	if _, err := s.CreateGroup(ctx, "nope", "X", ""); !errors.Is(err, ErrNotFound) {
		t.Errorf("a group in a missing workspace: %v", err)
	}
	in := &core.Session{GroupID: g.ID, WorkspaceID: core.DefaultWorkspace}
	loose := &core.Session{WorkspaceID: w.ID}
	plain := &core.Session{}
	for _, sess := range []*core.Session{in, loose, plain} {
		must(t, s.CreateSession(ctx, sess))
	}
	if in.WorkspaceID != w.ID || loose.WorkspaceID != w.ID || plain.WorkspaceID != core.DefaultWorkspace {
		t.Errorf("sessions in %q %q %q", in.WorkspaceID, loose.WorkspaceID, plain.WorkspaceID)
	}

	// Out of their group into another workspace, and back into a group.
	must(t, s.MoveSessions(ctx, core.DefaultWorkspace, "", in.ID))
	if got, _ := s.Session(ctx, in.ID); got.GroupID != "" || got.WorkspaceID != core.DefaultWorkspace {
		t.Errorf("moved out: %+v", got)
	}
	must(t, s.MoveSessions(ctx, "", "", loose.ID)) // no group, in its own workspace
	if got, _ := s.Session(ctx, loose.ID); got.WorkspaceID != w.ID {
		t.Errorf("stayed in %q", got.WorkspaceID)
	}
	must(t, s.MoveSessions(ctx, "", g.ID, in.ID))
	if got, _ := s.Session(ctx, in.ID); got.GroupID != g.ID || got.WorkspaceID != w.ID {
		t.Errorf("moved in: %+v", got)
	}

	// A group moves with its sessions, unless its name is taken there.
	if err := s.SetGroupWorkspace(ctx, core.DefaultWorkspace, g.ID); !errors.Is(err, ErrDuplicateName) {
		t.Errorf("into a workspace with a Backend: %v", err)
	}
	must(t, s.RenameGroup(ctx, other.ID, "Old backend"))
	must(t, s.SetGroupWorkspace(ctx, core.DefaultWorkspace, g.ID))
	if got, _ := s.Session(ctx, in.ID); got.WorkspaceID != core.DefaultWorkspace {
		t.Errorf("its session stayed in %q", got.WorkspaceID)
	}
	if err := s.SetGroupWorkspace(ctx, "nope", g.ID); !errors.Is(err, ErrNotFound) {
		t.Errorf("into a missing workspace: %v", err)
	}

	// Archived, a name is free again; and it goes only once it's empty.
	at := time.Date(2026, 12, 1, 0, 0, 0, 0, time.UTC)
	must(t, s.SetWorkspaceArchived(ctx, w.ID, at))
	if live, _ := s.Workspaces(ctx, false); len(live) != 1 {
		t.Errorf("live = %d", len(live))
	}
	if got, _ := s.Workspace(ctx, w.ID); !got.ArchivedAt.Equal(at) {
		t.Errorf("archived at %v", got.ArchivedAt)
	}
	must(t, s.CreateWorkspace(ctx, &core.Workspace{Name: "Clients"}))
	if err := s.DeleteWorkspace(ctx, w.ID); err == nil {
		t.Error("deleted with a session in it")
	}
	must(t, s.DeleteSession(ctx, loose.ID))
	must(t, s.DeleteWorkspace(ctx, w.ID))
	if err := s.DeleteWorkspace(ctx, core.DefaultWorkspace); err == nil {
		t.Error("deleted the default")
	}
	must(t, s.SetWorkspaceSortKey(ctx, core.DefaultWorkspace, 99))
	if all, _ := s.Workspaces(ctx, true); all[len(all)-1].ID != core.DefaultWorkspace {
		t.Errorf("order = %+v", all)
	}
}

func TestSetsKeepTheirWorkspace(t *testing.T) {
	s, _ := open(t)
	w := &core.Workspace{Name: "Work"}
	must(t, s.CreateWorkspace(ctx, w))
	a, b, c := &core.Session{WorkspaceID: w.ID}, &core.Session{}, &core.Session{}
	for _, sess := range []*core.Session{a, b, c} {
		must(t, s.CreateSession(ctx, sess))
	}
	set, err := s.CreateSet(ctx, "", a.ID, b.ID)
	must(t, err)
	must(t, s.AddToSet(ctx, set.ID, c.ID, ""))
	for _, id := range []string{b.ID, c.ID} {
		if got, _ := s.Session(ctx, id); got.WorkspaceID != w.ID {
			t.Errorf("%s in %q", id, got.WorkspaceID)
		}
	}
	// A member keeps its set's workspace when it's saved.
	got, _ := s.Session(ctx, b.ID)
	got.WorkspaceID = core.DefaultWorkspace
	must(t, s.UpdateSession(ctx, got))
	if again, _ := s.Session(ctx, b.ID); again.WorkspaceID != w.ID {
		t.Errorf("left its set's workspace: %q", again.WorkspaceID)
	}
}
