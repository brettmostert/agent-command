package cli

import (
	"encoding/json"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
)

func workspaceID(t *testing.T, name string) string {
	t.Helper()
	var found []foundWorkspace
	must(t, json.Unmarshal([]byte(mustRun(t, "workspace", "find", name, "--json")), &found))
	if len(found) != 1 {
		t.Fatalf("found %+v", found)
	}
	return found[0].ID
}

func workspacesJSON(t *testing.T, args ...string) []ipc.Workspace {
	t.Helper()
	var ws []ipc.Workspace
	must(t, json.Unmarshal([]byte(mustRun(t, append([]string{"workspace", "list", "--json"}, args...)...)), &ws))
	return ws
}

// acmd workspace: make, find, edit, reorder, archive and unarchive them, by
// id; and put groups and sessions in them.
func TestWorkspacesFromTheCLI(t *testing.T) {
	env(t)
	ws := workspacesJSON(t)
	if len(ws) != 1 || !ws[0].Default || ws[0].ID != core.DefaultWorkspace {
		t.Fatalf("to start with: %+v", ws)
	}
	if out := mustRun(t, "workspace", "list"); !strings.Contains(out, "(local)") || !strings.Contains(out, "WORKSPACE") {
		t.Errorf("list:\n%s", out)
	}

	dir := filepath.Join(t.TempDir(), "work")
	out := mustRun(t, "workspace", "create", "Work", "--description", "Client work", "--folder", dir,
		"--link", "Docs=https://example.com/docs", "--link", "https://github.com/x/y")
	work := workspaceID(t, "work")
	if !strings.Contains(out, `Created workspace "Work" at `) || !strings.Contains(out, work) {
		t.Errorf("create: %s", out)
	}
	if _, err := acmd(t, "workspace", "create", "work"); err == nil {
		t.Error("a second Work was made")
	}
	if _, err := acmd(t, "workspace", "find", "nothing"); err == nil {
		t.Error("find with no match passed")
	}
	got := workspacesJSON(t)[1]
	if got.Path != dir || got.Description != "Client work" || len(got.Links) != 2 || got.Links[0].Name != "Docs" || got.Links[1].Name != "" {
		t.Errorf("made %+v", got)
	}

	// Edit changes what's given and keeps the rest.
	mustRun(t, "workspace", "edit", work, "--name", "Clients")
	got = workspacesJSON(t)[1]
	if got.Name != "Clients" || got.Path != dir || len(got.Links) != 2 {
		t.Errorf("renamed %+v", got)
	}
	mustRun(t, "workspace", "setup", work, "npm ci")
	if got = workspacesJSON(t)[1]; got.WorktreeSetup != "npm ci" {
		t.Errorf("setup %+v", got)
	}
	mustRun(t, "workspace", "edit", work, "--name", "Clients") // an edit keeps it
	mustRun(t, "workspace", "setup", work, "--clear")
	if got = workspacesJSON(t)[1]; got.WorktreeSetup != "" || got.Name != "Clients" {
		t.Errorf("setup cleared %+v", got)
	}
	if _, err := acmd(t, "workspace", "setup", work); ExitCode(err) != exitUsage {
		t.Errorf("setup with nothing: %v", err)
	}
	mustRun(t, "workspace", "edit", work, "--clear-folder", "--clear-links", "--description", "")
	got = workspacesJSON(t)[1]
	if got.Path != "" || len(got.Links) != 0 || got.Description != "" {
		t.Errorf("cleared %+v", got)
	}
	if _, err := acmd(t, "workspace", "edit", "Clients", "--name", "x"); err == nil || !strings.Contains(err.Error(), "acmd workspace find") {
		t.Errorf("edit by name: %v", err)
	}
	if _, err := acmd(t, "workspace", "edit", work, "--folder", dir, "--clear-folder"); ExitCode(err) != exitUsage {
		t.Errorf("a folder and --clear-folder: %v", err)
	}

	// Groups and sessions go in it.
	mustRun(t, "group", "create", "API", "--workspace", work)
	api := groupID(t, "API")
	mustRun(t, "move", "c-auth", api)
	mustRun(t, "move", "c-docs", "--no-group", "--workspace", work)
	if _, err := acmd(t, "move", "c-flaky", api, "--workspace", work); ExitCode(err) != exitUsage {
		t.Errorf("--workspace with a group: %v", err)
	}
	if got := names(listJSON(t, "--workspace", work)); !strings.Contains(got, "auth") || !strings.Contains(got, "docs") || strings.Contains(got, "flaky") {
		t.Errorf("--workspace: %s", got)
	}
	if out := mustRun(t, "group", "list", "--workspace", work); !strings.Contains(out, "API") || !strings.Contains(out, "Clients") {
		t.Errorf("group list --workspace:\n%s", out)
	}
	if out := mustRun(t, "list"); !strings.Contains(out, "Clients") {
		t.Errorf("list shows no workspace:\n%s", out)
	}
	mustRun(t, "group", "workspace", api, core.DefaultWorkspace)
	if got := names(listJSON(t, "--workspace", work)); strings.Contains(got, "auth") {
		t.Errorf("the group's session stayed: %s", got)
	}
	mustRun(t, "group", "workspace", api, work)

	// Reorder.
	mustRun(t, "workspace", "move", work, "--before", core.DefaultWorkspace)
	if ws := workspacesJSON(t); ws[0].ID != work {
		t.Errorf("order: %+v", ws)
	}
	if _, err := acmd(t, "workspace", "move", work); ExitCode(err) != exitUsage {
		t.Errorf("move with no neighbor: %v", err)
	}

	// Archive asks first, then takes everything in it; the default can't go.
	if _, err := acmd(t, "workspace", "archive", core.DefaultWorkspace, "--yes"); err == nil {
		t.Error("archived the default")
	}
	if _, err := acmd(t, "workspace", "archive", work); err == nil || !strings.Contains(err.Error(), "--yes") {
		t.Errorf("archive without confirmation: %v", err)
	}
	mustRun(t, "workspace", "archive", work, "--yes")
	if ws := workspacesJSON(t); len(ws) != 1 {
		t.Errorf("live after archive: %+v", ws)
	}
	if ws := workspacesJSON(t, "--archived"); len(ws) != 2 {
		t.Errorf("with the archive: %+v", ws)
	}
	if got := names(listJSON(t, "--workspace", work)); got != "" {
		t.Errorf("live in it: %s", got)
	}
	if _, err := acmd(t, "group", "create", "X", "--workspace", work); err == nil || !strings.Contains(err.Error(), "unarchive") {
		t.Errorf("a group in an archived workspace: %v", err)
	}
	mustRun(t, "workspace", "create", "clients") // its name, live again
	if _, err := acmd(t, "workspace", "unarchive", work); err == nil || !strings.Contains(err.Error(), "--as") {
		t.Errorf("unarchive over a live name: %v", err)
	}
	mustRun(t, "workspace", "unarchive", work, "--as", "Clients 2", "--sessions")
	if got := names(listJSON(t, "--workspace", work)); !strings.Contains(got, "docs") || !strings.Contains(got, "auth") {
		t.Errorf("after unarchive: %s", got)
	}
	if _, err := acmd(t, "workspace", "unarchive", work); err == nil {
		t.Error("unarchived a live one")
	}

	// A session or group comes back in another workspace if asked.
	mustRun(t, "archive", "c-docs", "--yes")
	docs := ""
	for _, s := range listJSON(t, "--archived") {
		if strings.Contains(s.Name, "docs") {
			docs = s.ID
		}
	}
	mustRun(t, "unarchive", docs, "--workspace", core.DefaultWorkspace)
	for _, s := range listJSON(t) {
		if s.ID == docs && s.WorkspaceID != core.DefaultWorkspace {
			t.Errorf("unarchived into %q", s.WorkspaceID)
		}
	}
	mustRun(t, "group", "archive", api, "--yes")
	mustRun(t, "group", "unarchive", api, "--workspace", core.DefaultWorkspace)
	if out := mustRun(t, "group", "list", "--workspace", core.DefaultWorkspace); !strings.Contains(out, "API") {
		t.Errorf("unarchived group:\n%s", out)
	}

	// Purge clears an archived workspace with the rest of the archive.
	mustRun(t, "workspace", "archive", work, "--yes")
	out = mustRun(t, "purge", "--yes")
	if !strings.Contains(out, "archived workspace(s)") {
		t.Errorf("purge: %s", out)
	}
	if ws := workspacesJSON(t, "--archived"); len(ws) != 2 {
		t.Errorf("after purge: %+v", ws)
	}
}

func TestParseLinks(t *testing.T) {
	got := parseLinks([]string{"Docs=https://x.dev/a=b", "https://y.dev/?q=1", " Repo = https://z.dev "})
	want := []core.Link{{Name: "Docs", URL: "https://x.dev/a=b"}, {URL: "https://y.dev/?q=1"}, {Name: "Repo", URL: "https://z.dev"}}
	if len(got) != len(want) {
		t.Fatalf("got %+v", got)
	}
	for i := range want {
		if got[i] != want[i] {
			t.Errorf("%d: %+v, want %+v", i, got[i], want[i])
		}
	}
}

// acmd new --workspace puts a session in no group in that workspace; one with
// no folder of its own starts in the workspace's, else the current one.
func TestNewInAWorkspace(t *testing.T) {
	f := newFakeDaemon(t)
	f.reply(ipc.OpSnapshot, ipc.Snapshot{Workspaces: ipc.WorkspacesOf([]*core.Workspace{
		{ID: core.DefaultWorkspace, Name: "mac"}, {ID: "w2", Name: "Work", Path: "/w/work"}, {ID: "w3", Name: "Old", ArchivedAt: time.Date(2026, 11, 1, 0, 0, 0, 0, time.UTC)}})})
	var news []ipc.NewRequest
	f.handle(ipc.OpNew, func(raw json.RawMessage) (any, error) {
		var r ipc.NewRequest
		must(t, json.Unmarshal(raw, &r))
		news = append(news, r)
		return ipc.SessionOf(&core.Session{ID: "s", Name: "s", Cwd: r.Cwd}), nil
	})
	mustRun(t, "new", "--workspace", "w2", "--harness", "terminal")
	mustRun(t, "new", "--workspace", core.DefaultWorkspace, "--harness", "terminal")
	if _, err := acmd(t, "new", "--workspace", "w3", "--harness", "terminal"); err == nil || !strings.Contains(err.Error(), "archived") {
		t.Errorf("new in an archived workspace: %v", err)
	}
	if _, err := acmd(t, "new", "--workspace", "nope", "--harness", "terminal"); err == nil {
		t.Error("new in a missing workspace")
	}
	if len(news) != 2 || news[0].WorkspaceID != "w2" || news[0].Cwd != "" || news[1].Cwd == "" {
		t.Errorf("asked %+v", news)
	}
}

// acmd new inside a session makes the new one its child: its parent is
// ACMD_SESSION_ID, unless --no-parent says it's on its own. One the daemon
// doesn't have (a shell that outlived its session, or another daemon's) is
// left out.
func TestNewInsideASessionIsItsChild(t *testing.T) {
	f := newFakeDaemon(t)
	f.reply(ipc.OpSnapshot, ipc.Snapshot{Sessions: []*ipc.Session{ipc.SessionOf(&core.Session{ID: "01PARENT", Name: "api"}),
		ipc.SessionOf(&core.Session{ID: "01FAR", Name: "far", Host: "studio"})}})
	var news []ipc.NewRequest
	f.handle(ipc.OpNew, func(raw json.RawMessage) (any, error) {
		var r ipc.NewRequest
		must(t, json.Unmarshal(raw, &r))
		news = append(news, r)
		return ipc.SessionOf(&core.Session{ID: "s", Name: "s", Cwd: r.Cwd, ParentSession: r.Parent}), nil
	})
	t.Setenv("ACMD_SESSION_ID", "01PARENT")
	mustRun(t, "new", "--harness", "terminal")
	mustRun(t, "new", "--harness", "terminal", "--no-parent")
	t.Setenv("ACMD_SESSION_ID", "")
	mustRun(t, "new", "--harness", "terminal")
	t.Setenv("ACMD_SESSION_ID", "01GONE")
	mustRun(t, "new", "--harness", "terminal")
	t.Setenv("ACMD_SESSION_ID", "01FAR")
	mustRun(t, "new", "--harness", "terminal")
	if len(news) != 5 || news[0].Parent != "01PARENT" || news[1].Parent != "" || news[2].Parent != "" || news[3].Parent != "" || news[4].Parent != "" {
		t.Errorf("asked %+v", news)
	}
}
