package ipc

import (
	"bytes"
	"encoding/json"
	"flag"
	"os"
	"path/filepath"
	"reflect"
	"regexp"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/gitdiff"
	"github.com/brettmostert/agent-command/internal/schedule"
	"github.com/brettmostert/agent-command/internal/transcript"
)

var update = flag.Bool("update", false, "rewrite testdata/wire")

var at = time.Date(2026, 11, 20, 9, 0, 0, 0, time.UTC)

// sampleSnapshot has a bit of everything clients show, as the daemon sends it.
// sampleSubagents are one sub-agent that finished and one still running.
var sampleSubagents = []core.Subagent{
	{ID: "a1f", Description: "Look at the auth code", Type: "Explore", Status: core.SubagentDone, StartedAt: at, ToolID: "toolu_1"},
	{ID: "b2e", Status: core.SubagentRunning},
}

func sampleSnapshot() Snapshot {
	sessions := []*core.Session{
		{ID: "s1", Name: "api", Description: "fix the login bug", GroupID: "g1", WorkspaceID: core.DefaultWorkspace, NameSource: core.NameAuto, Cwd: "/w/api",
			ClaudeSessionID: "c-1", Status: core.StatusWaiting, StatusDetail: "Allow Bash?", Unseen: true, Kind: core.KindHosted,
			HarnessKind: core.HarnessClaude, HarnessID: "h-work", HarnessName: "Work", Pid: 4242, Remote: true, CreatedAt: at, LastEventAt: at.Add(time.Minute), StatusSince: at.Add(time.Minute),
			Subagents: sampleSubagents},
		{ID: "s2", Name: "docs", GroupID: "g1", WorkspaceID: core.DefaultWorkspace, Cwd: "/w/docs", Worktree: "/state/worktrees/docs/docs", ParentSession: "s1", Status: core.StatusBusy, Kind: core.KindHosted, HarnessKind: core.HarnessClaude, HarnessID: "h-gone",
			SetID: "set1", SetOrder: 2, CreatedAt: at},
		// In no group, in the Clients workspace.
		{ID: "s3", Name: "shell", WorkspaceID: "w2", Cwd: "/w", Status: core.StatusDone, Kind: core.KindHosted, HarnessKind: core.HarnessTerminal,
			CreatedAt: at, ArchivedAt: at.Add(time.Hour)},
		{ID: "s4", Name: "build", WorkspaceID: core.DefaultWorkspace, Cwd: "/r/build", Status: core.StatusDone, Kind: core.KindHosted, HarnessKind: core.HarnessClaude,
			Host: "studio", RemoteID: "r9", JobID: "j1", CreatedAt: at},
	}
	groups := []*core.Group{
		{ID: "g1", Name: "Backend", Color: "blue", SortKey: 10, WorkspaceID: core.DefaultWorkspace, CreatedAt: at},
		{ID: "g2", Name: "Docs", SortKey: 20, WorkspaceID: "w2", Path: "/w/clients/docs", WorktreeSetup: "make deps", CreatedAt: at},
		// A schedule group: job j1's runs, inside g1.
		{ID: "sg1", Name: "nightly", Color: "blue", SortKey: 10, ParentID: "g1", WorkspaceID: core.DefaultWorkspace, JobID: "j1", CreatedAt: at},
		// A fan-out inside g1: one prompt in two harnesses, each in a worktree.
		{ID: "fo1", Name: "fix login", Color: "blue", SortKey: 20, ParentID: "g1", WorkspaceID: core.DefaultWorkspace, CreatedAt: at,
			FanOut: &core.FanOut{Prompt: "Fix the login bug", Dir: "/w/api", Worktree: true, Runs: []core.FanOutRun{
				{SessionID: "s6", HarnessID: "h-work", HarnessKind: core.HarnessClaude, Settings: map[string][]string{"model": {"opus"}, "permission-mode": {"auto"}}},
				{SessionID: "s7", HarnessKind: core.HarnessAntigravity}}}},
	}
	workspaces := []*core.Workspace{
		// This machine's default, named after it, and a workspace with a path
		// and links; then an archived one, and a host's default.
		{ID: core.DefaultWorkspace, Name: "mac", SortKey: 10, CreatedAt: at},
		{ID: "w2", Name: "Clients", Description: "Client work", Path: "/w/clients", WorktreeSetup: "npm ci", SortKey: 20, CreatedAt: at,
			Links: []core.Link{{Name: "Docs", URL: "https://example.com/docs"}, {URL: "https://github.com/example/repo"}}},
		{ID: "w3", Name: "Old", SortKey: 30, CreatedAt: at, ArchivedAt: at.Add(time.Hour)},
		{ID: core.DefaultWorkspace, Host: "studio", Name: "studio", SortKey: 10, CreatedAt: at},
	}
	job := &core.Job{ID: "j1", JobSpec: core.JobSpec{Name: "nightly", GroupID: "g1", Schedule: "0 2 * * *", Prompt: "Run the tests",
		Where: core.WhereFolder, Cwd: "/w/api", AutoArchive: true}, Cron: "0 2 * * *", Summary: "Every day at 2:00", CreatedAt: at, UpdatedAt: at,
		NextRun: at.Add(17 * time.Hour), LastRun: &core.JobRun{ID: 3, JobID: "j1", Due: at.Add(-7 * time.Hour), At: at.Add(-7 * time.Hour),
			Result: "started", SessionID: "s4"}, Form: &schedule.Form{Kind: schedule.FormDaily, Hour: 2}}
	// A type no client knows yet (design 7.2): a folder in g1, holding a
	// session that names only its parent. Every client draws s5 in g1.
	folder := json.RawMessage(`{"type":"folder","id":"f1","parent":"g1","name":"api","path":"/w/api"}`)
	inFolder := &Session{Type: EntitySession, ID: "s5", Name: "lint", Parent: "f1", Cwd: "/w/api", Status: core.StatusDone,
		Kind: core.KindHosted, HarnessKind: core.HarnessTerminal, HarnessName: "Terminal", CreatedAt: at}
	return Snapshot{
		Sessions:   append(SessionsOf(sessions), inFolder),
		Groups:     GroupsOf(groups),
		Workspaces: WorkspacesOf(workspaces),
		Sets:       []Set{{Type: EntitySet, ID: "set1", Parent: "g1"}},
		Others:     []json.RawMessage{folder},
		Inbox: []core.InboxItem{{ID: 1, SessionID: "s1", Kind: "permission", Text: "Allow Bash: make test?", Options: []string{"Yes", "No"},
			At: at.Add(time.Minute), State: "open"}},
		Jobs: []*core.Job{job},
		Harnesses: []Harness{
			{Type: EntityHarness, ID: "h-claude", Name: "Claude", Kind: core.HarnessClaude, Title: "Claude", Icon: "claude", Order: 1, Installed: true, Folder: "/Users/me/.claude"},
			{Type: EntityHarness, ID: "h-work", Name: "Work", Kind: core.HarnessClaude, Title: "Claude", Icon: "claude", Order: 2, Installed: true,
				Settings: map[string][]string{"model": {"opus"}, "add-dir": {"~/docs"}, "skip-permissions": {"on"}},
				Args:     []string{"--chrome"}, ConfigDir: "~/.claude-work", Folder: "/Users/me/.claude-work",
				FanOutSettings: map[string][]string{"model": {"opus"}, "permission-mode": {"auto"}}},
			{Type: EntityHarness, ID: "h-agy", Name: "Antigravity", Kind: core.HarnessAntigravity, Title: "Antigravity", Icon: "antigravity", Order: 3},
		},
		Settings: map[string]any{"speech.enabled": true, "remote.port": 7443},
		Health:   []Health{{ID: "hooks", Severity: HealthWarning, Title: "Claude's hooks aren't installed", Fix: &HealthFix{Op: OpInit}}},
		Features: &Features{Host: HostFeatures{OS: "darwin", HarnessKinds: []string{"claude", "terminal"}, Sessions: true, Wake: true}, Device: DeviceFeatures{Speech: true}},
		Speech:   &SpeechState{Supported: true, Enabled: true, Installed: true, Voice: "af_bella"},
		Web:      &WebStatus{Enabled: true, Listening: true, Port: 7434, URL: "http://localhost:7434"},
		// Known hosts: one on the network, one reached through the tailnet.
		RemoteHosts: []RemoteHost{
			{Version: "v1", Name: "studio", Address: "10.0.0.2:7433", Fingerprint: "SHA256:" + strings.Repeat("s", 43), State: HostConnected, Sessions: 1},
			{Version: "v2", Name: "mini", Address: "acmd-mini:7433", Fingerprint: "SHA256:" + strings.Repeat("m", 43), Tailnet: true, State: HostConnecting},
		},
		Tailscale: &TailscaleStatus{Enabled: true, State: TailscaleRunning, Login: "you@example.com", Tailnet: "example.com",
			Name: "acmd-mac", DNSName: "acmd-mac.tail1234.ts.net", Addresses: []string{"100.64.0.1", "fd7a:115c:a1e0::1"},
			KeyExpiry: at.Add(180 * 24 * time.Hour)},
	}
}

// fixtures are what every client's tests decode: the daemon's answers as they
// go over the wire.
func fixtures() map[string]any {
	snap := sampleSnapshot()
	return map[string]any{
		"snapshot.json": snap,
		"session.json":  snap.Sessions[0],
		"results.json": Results{Results: []Result{{ID: "s1", OK: true, Note: "Kept its worktree /w/wt: it has changes that aren't committed."}, {ID: "s4", Code: CodeHostUnreachable, Error: "studio isn't reachable"},
			{ID: "nope", Code: CodeNotFound, Error: `no session "nope"`}}},
		// A session's history, newest first: your pick on a permission, and
		// the prompt before it.
		"inbox.json": InboxPage{Items: []core.InboxItem{
			{ID: 3, SessionID: "s1", Kind: core.InboxPermission, Text: "Allow Bash: make test?", Options: []string{"Yes", "No"},
				At: snap.Inbox[0].At.Add(time.Minute), Read: true, State: core.InboxResponded, HandledAt: snap.Inbox[0].At.Add(2 * time.Minute), Answer: "Yes"},
			{ID: 2, SessionID: "s1", Kind: core.InboxPrompt, Text: "run the tests\nthen lint", At: snap.Inbox[0].At,
				Read: true, State: core.InboxResponded, HandledAt: snap.Inbox[0].At},
		}, NextCursor: "b2"},
		"screen.json": Screen{ID: "s1", Text: "$ make test\nok", Lines: 2, Total: 40},
		// A transcript's newest page: one of each kind of entry.
		"transcript.json": Transcript{ID: "s1", Conversation: "conv-1", NextCursor: "bzE", End: 7, Entries: []transcript.Entry{
			{Seq: 1, Kind: transcript.KindPrompt, Time: at, Text: "fix the auth bug"},
			{Seq: 2, Kind: transcript.KindReply, Time: at, Text: "I'll look at the **token** check first."},
			{Seq: 3, Kind: transcript.KindTool, Time: at, Tool: "Bash", ToolID: "toolu_1", Summary: "go test ./internal/remote",
				Input: "{\n  \"command\": \"go test ./internal/remote\"\n}"},
			{Seq: 4, Kind: transcript.KindResult, Time: at, ToolID: "toolu_1", Text: "FAIL", Error: true, Cut: true},
			{Seq: 5, Kind: transcript.KindNote, Time: at, Text: "Interrupted"},
			{Seq: 6, Kind: transcript.KindReply, Text: "Fixed."},
		}, Subagents: sampleSubagents},
		// A session's changed files, and one of them with its hunks.
		"diff.json": Diff{ID: "s1", Diff: gitdiff.Diff{Root: "/w/api", Branch: "fix-auth", Base: "origin/main", Truncated: true,
			Worktrees: []gitdiff.Worktree{
				{Path: "/w/api", Branch: "fix-auth", Current: true},
				{Path: "/w/api-wt", Branch: "feat-ui"},
			},
			Files: []gitdiff.ChangedFile{
				{Path: "auth/token.go", Status: gitdiff.Modified, Uncommitted: true, Added: 2, Removed: 1},
				{Path: "docs/new name.md", OldPath: "docs/old.md", Status: gitdiff.Renamed},
				{Path: "logo.png", Status: gitdiff.Added, Untracked: true, Uncommitted: true, Binary: true},
				{Path: "undone.go", Status: gitdiff.Reverted, Uncommitted: true},
			}}},
		"diff_file.json": Diff{ID: "s1", Diff: gitdiff.Diff{Root: "/w/api", Branch: "fix-auth", Base: "origin/main", Files: []gitdiff.ChangedFile{
			{Path: "auth/token.go", Status: gitdiff.Modified, Uncommitted: true, Added: 2, Removed: 1, Truncated: true, Hunks: []gitdiff.Hunk{
				{Header: "@@ -4,2 +4,3 @@ func check() {", Lines: []gitdiff.DiffLine{
					{Kind: gitdiff.Context, Old: 4, New: 4, Text: "\tt := read()"},
					{Kind: gitdiff.Delete, Old: 5, Text: "\treturn t != nil"},
					{Kind: gitdiff.Add, New: 5, Text: "\tif t == nil {"},
					{Kind: gitdiff.Add, New: 6, Text: "\t\treturn false", Uncommitted: true},
					{Kind: gitdiff.Note, Text: "No newline at end of file"},
				}},
			}},
		}}},
		"fanout.json": FanOutResult{Group: snap.Groups[3], Sessions: []*Session{snap.Sessions[0]},
			Failed: []FanOutFailure{{Harness: "Antigravity", Error: "Antigravity isn't installed on this host"}}},
		"error.json": Response{Error: "build runs on studio, which can't send its screen yet", Code: CodeNotSupported},
		// The daemon's hello: the version agreed, its range, and its ops.
		"hello.json": Hello{Proto: 2, ProtoMin: 2, ProtoMax: 3, Version: "0.82.0", Pid: 42,
			Ops: []string{OpHello, OpSnapshot, OpSubscribe, OpMutate}},
	}
}

// The fixtures in testdata/wire are what the daemon sends; go test
// ./internal/ipc -update rewrites them after a change on purpose.
func TestWireFixtures(t *testing.T) {
	for name, v := range fixtures() {
		got, err := json.MarshalIndent(v, "", "  ")
		if err != nil {
			t.Fatal(err)
		}
		got = append(got, '\n')
		path := filepath.Join("testdata", "wire", name)
		if *update {
			if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
				t.Fatal(err)
			}
			if err := os.WriteFile(path, got, 0o644); err != nil {
				t.Fatal(err)
			}
			continue
		}
		want, err := os.ReadFile(path)
		if err != nil {
			t.Fatalf("%v (go test ./internal/ipc -update writes it)", err)
		}
		if !bytes.Equal(got, want) {
			t.Errorf("%s changed: the protocol changed. If that's meant, run go test ./internal/ipc -update and update every client.\n%s", name, got)
		}
		checkNames(t, name, got)
	}
}

var snake = regexp.MustCompile(`^[a-z][a-z0-9_]*$`)

// checkNames: every name is snake_case, no time is Go's zero, and nothing is
// null. Settings are keyed by setting, not names.
func checkNames(t *testing.T, file string, b []byte) {
	t.Helper()
	var v any
	if err := json.Unmarshal(b, &v); err != nil {
		t.Fatal(err)
	}
	var walk func(path string, v any)
	walk = func(path string, v any) {
		switch x := v.(type) {
		case map[string]any:
			for k, e := range x {
				if !snake.MatchString(k) {
					t.Errorf("%s: %s.%s isn't snake_case", file, path, k)
				}
				if k == "settings" || k == "fanout_settings" {
					continue
				}
				walk(path+"."+k, e)
			}
		case []any:
			for _, e := range x {
				walk(path+"[]", e)
			}
		case string:
			if len(x) > 4 && x[:5] == "0001-" {
				t.Errorf("%s: %s is Go's zero time; leave it out", file, path)
			}
		case nil:
			t.Errorf("%s: %s is null; leave it out", file, path)
		}
	}
	walk("", v)
}

func TestSessionOnTheWire(t *testing.T) {
	snap := sampleSnapshot()
	waiting, inSet, archived, onHost := snap.Sessions[0], snap.Sessions[1], snap.Sessions[2], snap.Sessions[3]
	if waiting.Parent != "g1" || waiting.Order != 0 || inSet.Parent != "set1" || inSet.Order != 2 || inSet.GroupID != "g1" {
		t.Errorf("parents: %+v %+v", waiting, inSet)
	}
	if waiting.Attention == nil || waiting.Attention.Reason != core.NeedsWaiting || !waiting.Attention.Since.Equal(at.Add(time.Minute)) || inSet.Attention != nil {
		t.Errorf("attention: %+v %+v", waiting.Attention, inSet.Attention)
	}
	if waiting.Agent != core.AgentClaude || waiting.DisplayName != "api" || !slices.Contains(waiting.Capabilities, core.CanAttach) {
		t.Errorf("what it is: %+v", waiting)
	}
	if archived.ArchivedAt.IsZero() || onHost.Host != "studio" {
		t.Errorf("archived and host: %+v %+v", archived, onHost)
	}
	if SessionOf(nil) != nil || (*Session)(nil).Core() != nil {
		t.Error("nil")
	}
}

// What the CLI makes of the snapshot is the daemon's sessions, groups and view.
func TestTheSnapshotBackAsCore(t *testing.T) {
	snap := sampleSnapshot()
	b, err := json.Marshal(snap)
	if err != nil {
		t.Fatal(err)
	}
	var back Snapshot
	if err := json.Unmarshal(b, &back); err != nil {
		t.Fatal(err)
	}
	if !reflect.DeepEqual(back.Sessions, snap.Sessions) || !reflect.DeepEqual(back.Groups, snap.Groups) {
		t.Errorf("round trip:\n%+v\n%+v", back.Sessions[0], snap.Sessions[0])
	}
	ss := back.CoreSessions()
	if ss[1].SetID != "set1" || ss[1].SetOrder != 2 || ss[0].SetID != "" || ss[2].HarnessKind != core.HarnessTerminal || ss[0].Status != core.StatusWaiting {
		t.Errorf("sessions: %+v %+v", ss[0], ss[1])
	}
	gs := back.CoreGroups()
	if gs[0].SortKey != 10 || gs[0].Color != "blue" || gs[1].SortKey != 20 {
		t.Errorf("groups: %+v %+v", gs[0], gs[1])
	}
	if back.Groups[0].Type != "group" || back.Groups[1].Order != 20 || back.Sessions[2].GroupID != "" || back.Sessions[2].Parent != "" {
		t.Errorf("group wire: %+v", back.Groups)
	}
	ws := back.CoreWorkspaces()
	if len(ws) != 4 || !ws[0].IsDefault() || ws[1].Path != "/w/clients" || len(ws[1].Links) != 2 || ws[1].Links[0].Name != "Docs" ||
		ws[2].ArchivedAt.IsZero() || ws[3].Host != "studio" {
		t.Errorf("workspaces: %+v", ws)
	}
	if !back.Workspaces[0].Default || back.Workspaces[1].Default || back.Workspaces[1].Type != EntityWorkspace ||
		back.Groups[1].WorkspaceID != "w2" || back.Sessions[2].WorkspaceID != "w2" || gs[1].WorkspaceID != "w2" || ss[2].WorkspaceID != "w2" {
		t.Errorf("workspace wire: %+v", back.Workspaces[0])
	}
	if strings.Contains(string(b), "view_state") || strings.Contains(string(b), "collapsed") {
		t.Error("the snapshot carries a view: each client keeps its own")
	}
}
