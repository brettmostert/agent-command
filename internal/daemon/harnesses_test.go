package daemon

import (
	"context"
	"maps"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"testing"

	"github.com/brettmostert/agent-command/internal/claudecli"
	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/errcode"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/reconcile"
	"github.com/brettmostert/agent-command/internal/store"
)

func harnessesOf(t *testing.T, c *ipc.Conn) ipc.Harnesses {
	t.Helper()
	var hs ipc.Harnesses
	must(t, c.Call(ipc.OpHarnesses, nil, &hs))
	return hs
}

func strp(s string) *string { return &s }

// Harnesses are added, renamed, changed and removed through ops, which
// check the name and the kind; the snapshot lists them.
func TestHarnessOps(t *testing.T) {
	p := testPaths(t)
	home := t.TempDir()
	var told [][]core.Harness
	var mu sync.Mutex
	start(t, p, func(c *Config) {
		c.Home = home
		c.HarnessesChanged = func(_ context.Context, hs []core.Harness) {
			mu.Lock()
			defer mu.Unlock()
			told = append(told, hs)
		}
	})
	c := dial(t, p)

	var work ipc.Harness
	must(t, c.Call(ipc.OpHarnessAdd, ipc.HarnessSave{Kind: core.HarnessClaude, Name: "My Work"}, &work))
	if work.ID == "" || work.Name != "My Work" || work.ConfigDir != "~/.claude-my_work" || work.Folder != filepath.Join(home, ".claude-my_work") ||
		work.Type != ipc.EntityHarness || work.Order != 3 || !work.Installed {
		t.Errorf("added = %+v", work)
	}
	for what, r := range map[string]ipc.HarnessSave{
		"a digit":        {Kind: core.HarnessClaude, Name: "Work2"},
		"no name":        {Kind: core.HarnessClaude, Name: " "},
		"taken":          {Kind: core.HarnessClaude, Name: "my_work"},
		"taken by agy":   {Kind: core.HarnessAntigravity, Name: "CLAUDE"},
		"no kind":        {Name: "Other"},
		"a terminal":     {Kind: core.HarnessTerminal, Name: "Shell"},
		"agy has no dir": {Kind: core.HarnessAntigravity, Name: "Gem", ConfigDir: strp("/x")},
	} {
		if err := c.Call(ipc.OpHarnessAdd, r, nil); codeOf(err) != errcode.Invalid {
			t.Errorf("%s: %v", what, err)
		}
	}

	// A rename keeps its folder (its sign-in is there) and its id.
	var renamed ipc.Harness
	must(t, c.Call(ipc.OpHarnessUpdate, ipc.HarnessSave{ID: work.ID, Name: "Job", Args: &[]string{"--agent", " ", "reviewer"}}, &renamed))
	if renamed.ID != work.ID || renamed.Name != "Job" || renamed.ConfigDir != "~/.claude-my_work" || !slices.Equal(renamed.Args, []string{"--agent", "reviewer"}) {
		t.Errorf("renamed = %+v", renamed)
	}

	// Its settings replace what it had; empty values go.
	var set ipc.Harness
	must(t, c.Call(ipc.OpHarnessUpdate, ipc.HarnessSave{ID: work.ID, Settings: &map[string][]string{
		"model": {"opus"}, "effort": {""}, "add-dir": {"/a", " "}, "skip-permissions": {"on"}}}, &set))
	if !maps.EqualFunc(set.Settings, map[string][]string{"model": {"opus"}, "add-dir": {"/a"}, "skip-permissions": {"on"}}, slices.Equal) ||
		!slices.Equal(set.Args, []string{"--agent", "reviewer"}) {
		t.Errorf("settings = %+v", set)
	}
	// Its fan-out settings are its own, beside its settings.
	var fo ipc.Harness
	must(t, c.Call(ipc.OpHarnessUpdate, ipc.HarnessSave{ID: work.ID, FanOutSettings: &map[string][]string{"permission-mode": {"auto"}, "effort": {""}}}, &fo))
	if !maps.EqualFunc(fo.FanOutSettings, map[string][]string{"permission-mode": {"auto"}}, slices.Equal) || fo.Settings["model"][0] != "opus" {
		t.Errorf("fan-out settings = %+v", fo)
	}
	if err := c.Call(ipc.OpHarnessUpdate, ipc.HarnessSave{ID: work.ID, FanOutSettings: &map[string][]string{"mode": {"auto"}}}, nil); codeOf(err) != errcode.Invalid {
		t.Errorf("agy's mode for fan-outs: %v", err)
	}
	for what, r := range map[string]ipc.HarnessSave{
		"no such setting":       {ID: work.ID, Settings: &map[string][]string{"sandbox": {"on"}}},
		"not a choice":          {ID: work.ID, Settings: &map[string][]string{"permission-mode": {"yolo"}}},
		"a setting in its args": {ID: work.ID, Args: &[]string{"--model=opus"}},
		"a flag acmd sets":      {ID: work.ID, Args: &[]string{"--session-id", "u"}},
		"agy's --conversation":  {Kind: core.HarnessAntigravity, Name: "Gem", Args: &[]string{"--conversation", "c"}},
	} {
		if err := c.Call(ipc.OpHarnessUpdate, r, nil); r.ID != "" && codeOf(err) != errcode.Invalid {
			t.Errorf("%s: %v", what, err)
		}
		if err := c.Call(ipc.OpHarnessAdd, r, nil); r.ID == "" && codeOf(err) != errcode.Invalid {
			t.Errorf("%s: %v", what, err)
		}
	}
	var cleared ipc.Harness
	must(t, c.Call(ipc.OpHarnessUpdate, ipc.HarnessSave{ID: work.ID, Settings: &map[string][]string{}}, &cleared))
	if cleared.Settings != nil {
		t.Errorf("cleared = %+v", cleared)
	}
	if err := c.Call(ipc.OpHarnessUpdate, ipc.HarnessSave{ID: work.ID, Kind: core.HarnessAntigravity}, nil); codeOf(err) != errcode.Invalid {
		t.Errorf("a kind change: %v", err)
	}
	if err := c.Call(ipc.OpHarnessUpdate, ipc.HarnessSave{ID: "nope", Name: "X"}, nil); codeOf(err) != errcode.NotFound {
		t.Errorf("no such harness: %v", err)
	}
	var std ipc.Harness
	must(t, c.Call(ipc.OpHarnessUpdate, ipc.HarnessSave{ID: work.ID, ConfigDir: strp("")}, &std))
	if std.ConfigDir != "" || std.Name != "Job" {
		t.Errorf("Claude's standard folder: %+v", std)
	}

	snap := snapshot(t, c)
	if len(snap.Harnesses) != 3 || snap.Harnesses[2].ID != work.ID {
		t.Errorf("snapshot = %+v", snap.Harnesses)
	}
	mu.Lock()
	if len(told) != 6 || len(told[0]) != 3 {
		t.Errorf("told %d times", len(told))
	}
	mu.Unlock()

	must(t, c.Call(ipc.OpHarnessRemove, ipc.HarnessRef{ID: work.ID}, nil))
	if hs := harnessesOf(t, c); len(hs.Harnesses) != 2 || hs.Default != hs.Harnesses[0].ID || !hs.Terminal {
		t.Errorf("after remove = %+v", hs)
	}
	if err := c.Call(ipc.OpHarnessRemove, ipc.HarnessRef{ID: work.ID}, nil); codeOf(err) != errcode.NotFound {
		t.Errorf("removed twice: %v", err)
	}
	if err := c.Call(ipc.OpHarnessAdd, "x", nil); codeOf(err) != errcode.BadRequest {
		t.Errorf("a request that isn't one: %v", err)
	}
}

// A session runs in its harness: its program, arguments and folder go to its
// host. Removing the harness leaves the session, and resuming it uses its
// kind's default harness. A harness a job runs is never removed.
func TestSessionsRunInTheirHarness(t *testing.T) {
	d, fh, _, _ := jobDaemon(t)
	ctx := context.Background()
	d.cfg.Home = t.TempDir()
	out, err := d.saveHarness(ctx, []byte(`{"kind":"claude","name":"Work","command":"/bin/claude-work","args":["--x"]}`), true)
	must(t, err)
	work := out.(ipc.Harness)

	s, err := d.hostSession(ctx, ipc.NewRequest{Cwd: t.TempDir(), HarnessID: work.ID})
	must(t, err)
	r := fh.requests()
	if s.HarnessID != work.ID || s.HarnessKind != core.HarnessClaude || len(r) != 1 || r[0].Harness == nil ||
		r[0].Harness.Command != "/bin/claude-work" || r[0].Harness.ConfigDir != "~/.claude-work" || r[0].Kind != core.HarnessClaude {
		t.Errorf("session %+v, request %+v", s, r)
	}
	// By kind: its first harness. A terminal: none.
	agy, err := d.hostSession(ctx, ipc.NewRequest{Cwd: t.TempDir(), HarnessKind: core.HarnessAntigravity})
	must(t, err)
	if agy.HarnessID != kindID(t, d, core.HarnessAntigravity) {
		t.Errorf("by kind: %+v", agy)
	}
	term, err := d.hostSession(ctx, ipc.NewRequest{Cwd: t.TempDir(), HarnessKind: core.HarnessTerminal})
	must(t, err)
	if term.HarnessID != "" || term.HarnessKind != core.HarnessTerminal || fh.requests()[2].Harness != nil {
		t.Errorf("terminal: %+v", term)
	}
	if _, err := d.hostSession(ctx, ipc.NewRequest{Cwd: "/", HarnessID: "nope"}); resultOf("", err).Code != errcode.NotFound {
		t.Errorf("no such harness: %v", err)
	}
	if _, err := d.hostSession(ctx, ipc.NewRequest{Cwd: "/", HarnessID: work.ID, HarnessKind: core.HarnessAntigravity}); resultOf("", err).Code != errcode.Invalid {
		t.Errorf("the wrong kind: %v", err)
	}

	job := folderJob(t.TempDir())
	job.HarnessID = work.ID
	saved := mustSave(t, d, job)
	if _, err := d.removeHarness(ctx, []byte(`{"id":"`+work.ID+`"}`)); resultOf("", err).Code != errcode.Conflict || !strings.Contains(err.Error(), saved.Name) {
		t.Errorf("a job's harness: %v", err)
	}
	must(t, d.store.DeleteJob(ctx, saved.ID))
	if _, err := d.removeHarness(ctx, []byte(`{"id":"`+work.ID+`"}`)); err != nil {
		t.Fatal(err)
	}
	kept, err := d.store.Session(ctx, s.ID)
	must(t, err)
	h, err := d.harnessForSession(ctx, kept)
	if err != nil || kept.HarnessID != work.ID || h.ID != kindID(t, d, core.HarnessClaude) {
		t.Errorf("a removed harness's session: %+v, now %+v %v", kept, h, err)
	}
}

type folderAgents struct {
	dir    string
	agents []claudecli.Agent
}

func (f folderAgents) Agents(context.Context) ([]claudecli.Agent, error) { return f.agents, nil }
func (f folderAgents) Stop(context.Context, string) error                { return nil }
func (f folderAgents) Remove(context.Context, string) error              { return nil }

// Each Claude harness's history comes from its own folder only, and Claude's
// background sessions are listed in every folder.
func TestHarnessFoldersHistoryAndAgents(t *testing.T) {
	sessionsHere(t)
	p := testPaths(t)
	home := t.TempDir()
	std, work := t.TempDir(), filepath.Join(home, ".claude-work")
	must(t, os.MkdirAll(work, 0o700))
	writeConversation(t, std, "11111111-aaaa-4aaa-8aaa-aaaaaaaaaaaa", "/w/std", "standard")
	writeConversation(t, work, "22222222-bbbb-4bbb-8bbb-bbbbbbbbbbbb", "/w/work", "work")
	pid, idle := 1, "idle"
	start(t, p, func(c *Config) {
		c.Home, c.ClaudeDir, c.Hosts = home, std, &fakeHosts{paths: p}
		c.Agents = folderAgents{agents: []claudecli.Agent{{SessionID: "11111111-aaaa-4aaa-8aaa-aaaaaaaaaaaa", Kind: "interactive", Pid: &pid, Status: &idle}}}
		c.ClaudeFor = func(h core.Harness) reconcile.Lister {
			return folderAgents{dir: h.ConfigDir, agents: []claudecli.Agent{{SessionID: "22222222-bbbb-4bbb-8bbb-bbbbbbbbbbbb", Kind: "interactive", Pid: &pid, Status: &idle}}}
		}
	})
	c := dial(t, p)
	var work1 ipc.Harness
	must(t, c.Call(ipc.OpHarnessAdd, ipc.HarnessSave{Kind: core.HarnessClaude, Name: "Work"}, &work1))
	must(t, c.Call(ipc.OpHarnessAdd, ipc.HarnessSave{Kind: core.HarnessClaude, Name: "Same", ConfigDir: strp("~/.claude-work")}, nil))

	list := resumableOf(t, c)
	byHarness, names := map[string]string{}, map[string]string{}
	for _, x := range list {
		byHarness[x.Name], names[x.Name] = x.HarnessID, x.HarnessName
		if !x.AgentLive {
			t.Errorf("%s isn't live: each folder's agents are listed", x.Name)
		}
	}
	claude := harnessesOf(t, c).Harnesses[0].ID
	if len(list) != 2 || byHarness["standard"] != claude || byHarness["work"] != work1.ID || names["work"] != "Work" {
		t.Errorf("resumable = %+v", list)
	}
	s := newSess(t, c, ipc.NewRequest{HarnessID: work1.ID, Resume: "22222222"})
	if s.HarnessID != work1.ID || s.Cwd != "/w/work" {
		t.Errorf("resumed in its harness: %+v", s)
	}
	if err := c.Call(ipc.OpNew, ipc.NewRequest{Resume: "22222222"}, nil); err == nil {
		t.Error("the standard folder's history has no work session")
	}
}

// The settings config.toml had before harnesses are ignored: the daemon
// starts, its harnesses keep their own settings, the default falls back to
// the first installed harness, and config.toml is left as it is.
func TestOldHarnessSettingsAreIgnored(t *testing.T) {
	p := settingsPaths(t)
	must(t, os.MkdirAll(p.ConfigDir, 0o700))
	const old = "claude_command = \"/opt/homebrew/bin/claude\"\nclaude_args = [\"--model\", \"opus\"]\n" +
		"agy_command = \"/opt/agy\"\nagy_args = [\"--mode\", \"plan\"]\ndefault_harness = \"claude\"\n\n[notify]\ncooldown = \"1m\"\n"
	must(t, os.WriteFile(p.Config(), []byte(old), 0o600))
	start(t, p, withConfig(p, func(c *Config) {
		c.Installed = func(h core.Harness) bool { return h.Kind == core.HarnessAntigravity }
	}))
	c := dial(t, p)
	hs := harnessesOf(t, c)
	claude, agy := hs.Harnesses[0], hs.Harnesses[1]
	for _, h := range []ipc.Harness{claude, agy} {
		if h.Command != "" || len(h.Args) != 0 || len(h.Settings) != 0 {
			t.Errorf("%s took the old settings: %+v", h.Name, h)
		}
	}
	if hs.Default != agy.ID {
		t.Errorf("default = %q, want the first installed harness %q", hs.Default, agy.ID)
	}
	text, err := os.ReadFile(p.Config())
	must(t, err)
	if string(text) != old {
		t.Errorf("config.toml changed:\n%s", text)
	}
}

// Each harness's args lose the flags a setting has, into its settings (one
// already set keeps its value), and the flags acmd sets itself. It's done
// each time the daemon starts, and changes nothing the second time.
func TestHarnessArgsMoveIntoSettings(t *testing.T) {
	p := testPaths(t)
	must(t, p.Ensure())
	st, err := store.Open(context.Background(), p.DB())
	must(t, err)
	hs, err := st.Harnesses(context.Background())
	must(t, err)
	claude, agy := hs[0], hs[1]
	claude.Args = []string{"--model", "opus", "--add-dir", "/a", "/b", "--chrome", "-n", "x", "--effort=low"}
	claude.Settings = map[string][]string{"effort": {"max"}}
	agy.Args = []string{"--sandbox", "-i=go", "--agent", "r"}
	must(t, st.SaveHarness(context.Background(), &claude))
	must(t, st.SaveHarness(context.Background(), &agy))
	must(t, st.Close())

	for range 2 {
		r := start(t, p)
		c, err := ipc.Dial(context.Background(), p.Socket(), ipc.Hello{Proto: ipc.Proto, Version: testVersion})
		must(t, err)
		hs := harnessesOf(t, c).Harnesses
		c.Close()
		if !slices.Equal(hs[0].Args, []string{"--chrome"}) ||
			!maps.EqualFunc(hs[0].Settings, map[string][]string{"model": {"opus"}, "add-dir": {"/a", "/b"}, "effort": {"max"}}, slices.Equal) {
			t.Errorf("claude = %+v", hs[0])
		}
		if !slices.Equal(hs[1].Args, []string{"--agent", "r"}) || !maps.EqualFunc(hs[1].Settings, map[string][]string{"sandbox": {"on"}}, slices.Equal) {
			t.Errorf("agy = %+v", hs[1])
		}
		r.cancel()
		<-r.Done
	}
}
