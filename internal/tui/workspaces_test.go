package tui

import (
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
)

// workspaceSnapshot has two workspaces here, one archived, and a host's.
func workspaceSnapshot() ipc.Snapshot {
	t0 := time.Date(2026, 11, 23, 9, 0, 0, 0, time.UTC)
	sessions := []*core.Session{
		{ID: "L1", Name: "api", WorkspaceID: core.DefaultWorkspace, Kind: core.KindHosted, Status: core.StatusBusy, CreatedAt: t0},
		{ID: "L2", Name: "web", WorkspaceID: "w2", GroupID: "g2", Kind: core.KindHosted, Status: core.StatusWaiting, CreatedAt: t0},
		{ID: "L3", Name: "old", WorkspaceID: "w3", Kind: core.KindHosted, Status: core.StatusArchived, CreatedAt: t0, ArchivedAt: t0},
		{ID: "r1", Name: "docs", WorkspaceID: core.DefaultWorkspace, Host: "studio", Kind: core.KindHosted, Status: core.StatusDone, CreatedAt: t0},
	}
	groups := []*core.Group{{ID: "g2", Name: "Clients", WorkspaceID: "w2", SortKey: 1}}
	workspaces := []*core.Workspace{
		{ID: core.DefaultWorkspace, Name: "mac", SortKey: 10},
		{ID: "w2", Name: "Work", Path: "/w/work", SortKey: 20},
		{ID: "w3", Name: "Old", SortKey: 30, ArchivedAt: t0},
		{ID: core.DefaultWorkspace, Host: "studio", Name: "studio", SortKey: 10},
	}
	return ipc.Snapshot{Sessions: ipc.SessionsOf(sessions), Groups: ipc.GroupsOf(groups), Workspaces: ipc.WorkspacesOf(workspaces),
		RemoteHosts: []ipc.RemoteHost{{Name: "studio", State: ipc.HostConnected}},
		Features:    &ipc.Features{Host: ipc.HostFeatures{OS: "darwin", Sessions: true}}}
}

// All workspaces shows each under its heading, a host's marked remote; w
// goes through them one at a time, then back to all. The choice is the
// terminal UI's own, kept in its view file.
func TestPickingAWorkspace(t *testing.T) {
	file := filepath.Join(t.TempDir(), "tui-view.json")
	h := newHarnessWith(t, workspaceSnapshot(), file)
	s := h.screen()
	for _, want := range []string{"all workspaces", "▣ mac (local)", "▣ Work", "▣ studio (remote)", "api", "web", "docs"} {
		if !strings.Contains(s, want) {
			t.Errorf("all workspaces lacks %q:\n%s", want, s)
		}
	}
	if strings.Contains(s, "Old") {
		t.Errorf("an archived workspace shows without the archive:\n%s", s)
	}

	h.key("w") // this machine's default
	s = h.screen()
	if !strings.Contains(s, "acmd · 1 sessions · mac (local)") || strings.Contains(s, "▣") || strings.Contains(s, "web") || strings.Contains(s, "studio") {
		t.Errorf("one workspace:\n%s", s)
	}
	if v := LoadView(file); v.Workspace == nil || v.Workspace.ID != core.DefaultWorkspace || v.Workspace.Host != "" {
		t.Errorf("kept %+v", v.Workspace)
	}
	h.key("w") // Work
	if s = h.screen(); !strings.Contains(s, "web") || strings.Contains(s, "api") || !strings.Contains(s, "· Work") {
		t.Errorf("Work:\n%s", s)
	}
	// n there starts in it; with no folder typed, at its path.
	h.key("n", "enter")
	if calls := h.d.called(); len(calls) != 1 || !strings.Contains(calls[0], `"workspace_id":"w2"`) {
		t.Errorf("new in Work: %v", calls)
	}
	h.key("w") // the host's
	if s = h.screen(); !strings.Contains(s, "docs") || strings.Contains(s, "This machine") || !strings.Contains(s, "studio (remote)") {
		t.Errorf("the host's:\n%s", s)
	}
	h.key("w") // all again
	if s = h.screen(); !strings.Contains(s, "▣ mac (local)") || LoadView(file).Workspace != nil {
		t.Errorf("back to all:\n%s", s)
	}
	h.key("W") // backwards: the last one
	if v := LoadView(file); v.Workspace == nil || v.Workspace.Host != "studio" {
		t.Errorf("W went to %+v", v.Workspace)
	}

	// The archive shows an archived workspace under its heading.
	h.key("w", "A")
	if s = h.screen(); !strings.Contains(s, "▣ Old (archived)") || !strings.Contains(s, "old") {
		t.Errorf("with the archive:\n%s", s)
	}

	// A workspace that's gone shows them all again.
	gone := newHarnessWith(t, sampleSnapshot(), file)
	if s := gone.screen(); !strings.Contains(s, "api") || !strings.Contains(s, "docs") {
		t.Errorf("a gone workspace:\n%s", s)
	}
}

// With no folder typed, n needs a workspace with a path.
func TestNewNeedsAFolderOrAWorkspacePath(t *testing.T) {
	h := newHarness(t, workspaceSnapshot())
	h.key("w", "n", "enter") // the default, with no path
	if len(h.d.called()) != 0 || !strings.Contains(h.m.status, "needs a folder") {
		t.Errorf("started with no folder: %v %q", h.d.called(), h.m.status)
	}
}
