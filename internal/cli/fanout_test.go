package cli

import (
	"encoding/json"
	"fmt"
	"path/filepath"
	"strings"
	"testing"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
)

var fanOutHarnesses = []ipc.Harness{
	{ID: "01BROKEN", Name: "Broken", Kind: core.HarnessClaude},
	{ID: "01CLAUDE", Name: "Claude", Kind: core.HarnessClaude},
	{ID: "01WORK", Name: "Work", Kind: core.HarnessClaude},
	{ID: "01AGY", Name: "Antigravity", Kind: core.HarnessAntigravity},
}

// fanOutResult is what the daemon answers: a session for each run, the
// ones of harness "01BROKEN" failed.
func fanOutResult(g *core.Group, runs []ipc.FanOutRun) ipc.FanOutResult {
	out := ipc.FanOutResult{Group: ipc.GroupOf(g)}
	for i, r := range runs {
		if r.HarnessID == "01BROKEN" {
			out.Failed = append(out.Failed, ipc.FanOutFailure{Harness: "Broken", Error: "isn't installed"})
			continue
		}
		out.Sessions = append(out.Sessions, ipc.SessionOf(&core.Session{ID: fmt.Sprintf("s%d", i), Name: g.Name + " - " + r.HarnessKind, Worktree: "/wt/" + fmt.Sprint(i)}))
	}
	return out
}

func TestFanOutNewSendsEachRun(t *testing.T) {
	f := newFakeDaemon(t)
	f.reply(ipc.OpSnapshot, ipc.Snapshot{Harnesses: fanOutHarnesses})
	var got []ipc.FanOutNewRequest
	f.handle(ipc.OpFanOutNew, func(raw json.RawMessage) (any, error) {
		var r ipc.FanOutNewRequest
		must(t, json.Unmarshal(raw, &r))
		got = append(got, r)
		return fanOutResult(&core.Group{ID: "01FAN", Name: "fix login", FanOut: &core.FanOut{Dir: r.Dir}}, r.Runs), nil
	})
	dir := t.TempDir()
	out := mustRun(t, "fanout", "new", "--run", "claude:model=opus,effort=high", "--run", "Work", "--run", "agy:add-dir=a,add-dir=b",
		"--dir", dir, "--no-worktree", "--", "Fix", "the", "login")
	if !strings.Contains(out, `Started fan-out "fix login" (01FAN)`) || !strings.Contains(out, "s0  fix login - claude, in worktree /wt/0") {
		t.Errorf("printed %s", out)
	}
	r := got[0]
	if r.Prompt != "Fix the login" || r.Dir != dir || r.Worktree == nil || *r.Worktree || len(r.Runs) != 3 {
		t.Fatalf("sent %+v", r)
	}
	if r.Runs[0].HarnessKind != core.HarnessClaude || r.Runs[0].Settings["model"][0] != "opus" || r.Runs[0].Settings["effort"][0] != "high" {
		t.Errorf("first run %+v", r.Runs[0])
	}
	if r.Runs[1].HarnessID != "01WORK" || r.Runs[2].HarnessKind != core.HarnessAntigravity || len(r.Runs[2].Settings["add-dir"]) != 2 {
		t.Errorf("runs %+v", r.Runs)
	}

	// --worktree asks for worktrees; a group gives the folder, so none is sent.
	mustRun(t, "fanout", "new", "--run", "claude", "--group", "01G", "--worktree", "--prompt", "go")
	if r := got[1]; r.Worktree == nil || !*r.Worktree || r.Dir != "" || r.GroupID != "01G" {
		t.Errorf("sent %+v", r)
	}
	// Where the worktrees go: a place as it is, a folder made whole.
	mustRun(t, "fanout", "new", "--run", "claude", "--worktree-folder", "inside", "--", "go")
	mustRun(t, "fanout", "new", "--run", "claude", "--worktree-folder", "wt", "--", "go")
	if got[2].WorktreeFolder != "inside" || !filepath.IsAbs(got[3].WorktreeFolder) || filepath.Base(got[3].WorktreeFolder) != "wt" {
		t.Errorf("worktree folders %q, %q", got[2].WorktreeFolder, got[3].WorktreeFolder)
	}
	got = got[:2]
	// With nothing given, the current folder.
	mustRun(t, "fanout", "new", "--run", "claude", "--", "go")
	if got[2].Dir == "" || got[2].Worktree != nil {
		t.Errorf("sent %+v", got[2])
	}

	// A run that didn't start fails the command, after printing the others.
	_, err := acmd(t, "fanout", "new", "--run", "claude", "--run", "01BROKEN", "--", "go")
	errContains(t, err, "1 of 2 didn't start")
}

func TestFanOutNewRefusesWhatItCantRun(t *testing.T) {
	f := newFakeDaemon(t)
	f.reply(ipc.OpSnapshot, ipc.Snapshot{Harnesses: fanOutHarnesses})
	for args, want := range map[string]string{
		"--run claude":                                "give the prompt",
		"--run claude --prompt a -- b":                "not both",
		"--run claude --worktree --no-worktree -- go": "not both",
		"--run terminal -- go":                        "not a terminal",
		"--run vim -- go":                             "vim",
		"--run claude:model -- go":                    "key=value",
		"--run claude --dir /no/such/folder -- go":    "isn't a folder",
		"-- go": "run",
	} {
		_, err := acmd(t, append([]string{"fanout", "new"}, strings.Fields(args)...)...)
		if err == nil || !strings.Contains(err.Error(), want) {
			t.Errorf("fanout new %s: %v, want %q", args, err, want)
		}
	}
}

// --session makes the fan-out from sessions that are there already, by id, in
// their own folders: no --dir default and no worktree flags.
func TestFanOutNewFromSessions(t *testing.T) {
	f := newFakeDaemon(t)
	f.reply(ipc.OpSnapshot, ipc.Snapshot{Harnesses: fanOutHarnesses})
	var got ipc.FanOutNewRequest
	f.handle(ipc.OpFanOutNew, func(raw json.RawMessage) (any, error) {
		must(t, json.Unmarshal(raw, &got))
		return ipc.FanOutResult{
			Group:    ipc.GroupOf(&core.Group{ID: "01FAN", Name: "fix login", FanOut: &core.FanOut{Dir: "/w"}}),
			Sessions: []*ipc.Session{ipc.SessionOf(&core.Session{ID: "01A", Name: "a"}), ipc.SessionOf(&core.Session{ID: "01B", Name: "b"})},
			Failed:   []ipc.FanOutFailure{{Harness: "shell", Error: "it's a terminal"}},
		}, nil
	})
	out, err := acmd(t, "fanout", "new", "--session", "01A", "--session", "01B", "--session", "01T", "--", "Fix", "the", "login")
	errContains(t, err, "1 of 3 was left out")
	if !strings.Contains(out, `Sent the prompt in fan-out "fix login" (01FAN)`) || !strings.Contains(out, "01A  a") {
		t.Errorf("printed %s", out)
	}
	if strings.Join(got.Sessions, ",") != "01A,01B,01T" || len(got.Runs) != 0 || got.Dir != "" || got.Prompt != "Fix the login" {
		t.Errorf("sent %+v", got)
	}
	for args, want := range map[string]string{
		"--session 01A --run claude -- go":  "not both",
		"--session 01A --no-worktree -- go": "no worktree flags",
		"-- go":                             "--session",
	} {
		_, err := acmd(t, append([]string{"fanout", "new"}, strings.Fields(args)...)...)
		if err == nil || !strings.Contains(err.Error(), want) {
			t.Errorf("fanout new %s: %v, want %q", args, err, want)
		}
	}
}

func TestFanOutAddRunsThePromptInMoreHarnesses(t *testing.T) {
	f := newFakeDaemon(t)
	fo := &core.Group{ID: "01FAN", Name: "fix login", FanOut: &core.FanOut{Prompt: "go", Dir: "/w"}}
	f.reply(ipc.OpSnapshot, ipc.Snapshot{Harnesses: fanOutHarnesses, Groups: []*ipc.Group{ipc.GroupOf(fo), ipc.GroupOf(&core.Group{ID: "01PLAIN", Name: "plain"})}})
	var got ipc.FanOutAddRequest
	f.handle(ipc.OpFanOutAdd, func(raw json.RawMessage) (any, error) {
		must(t, json.Unmarshal(raw, &got))
		return fanOutResult(fo, got.Runs), nil
	})
	if out := mustRun(t, "fanout", "add", "01FAN", "--run", "antigravity"); !strings.Contains(out, `Added fan-out "fix login"`) {
		t.Errorf("printed %s", out)
	}
	if got.GroupID != "01FAN" || got.Runs[0].HarnessKind != core.HarnessAntigravity {
		t.Errorf("sent %+v", got)
	}
	_, err := acmd(t, "fanout", "add", "01PLAIN", "--run", "claude")
	errContains(t, err, "isn't a fan-out")
	_, err = acmd(t, "fanout", "add", "01NONE", "--run", "claude")
	errContains(t, err, "no group")
	out := mustRun(t, "--json", "fanout", "add", "01FAN", "--run", "claude")
	var res ipc.FanOutResult
	if err := json.Unmarshal([]byte(out), &res); err != nil || len(res.Sessions) != 1 {
		t.Errorf("--json: %v %s", err, out)
	}
}

// --on makes a fan-out on a Remote host: its folder is the host's, its home by
// default.
func TestFanOutOnAHost(t *testing.T) {
	f := newFakeDaemon(t)
	var inner []ipc.RemoteCall
	f.handle(ipc.OpRemoteCall, func(data json.RawMessage) (any, error) {
		var rc ipc.RemoteCall
		must(t, json.Unmarshal(data, &rc))
		inner = append(inner, rc)
		switch rc.Op {
		case ipc.OpSnapshot:
			return ipc.Snapshot{Harnesses: fanOutHarnesses, Groups: []*ipc.Group{ipc.GroupOf(&core.Group{ID: "01FAN", Name: "fix", FanOut: &core.FanOut{}})}}, nil
		case ipc.OpFanOutNew, ipc.OpFanOutAdd:
			return fanOutResult(&core.Group{ID: "01FAN", Name: "fix"}, []ipc.FanOutRun{{HarnessKind: core.HarnessClaude}}), nil
		}
		return nil, fmt.Errorf("unexpected %s", rc.Op)
	})
	mustRun(t, "fanout", "new", "--on", "studio", "--run", "claude", "--dir", "src/shop", "--", "go")
	mustRun(t, "fanout", "new", "--on", "studio", "--run", "claude", "--", "go")
	mustRun(t, "fanout", "add", "01FAN", "--on", "studio", "--run", "claude")
	var dirs []string
	for _, rc := range inner {
		if rc.Host != "studio" {
			t.Errorf("%s went to %q", rc.Op, rc.Host)
		}
		if rc.Op == ipc.OpFanOutNew {
			var r ipc.FanOutNewRequest
			must(t, json.Unmarshal(rc.Data, &r))
			dirs = append(dirs, r.Dir)
		}
	}
	if len(dirs) != 2 || dirs[0] != "src/shop" || dirs[1] != "~" {
		t.Errorf("dirs %q", dirs)
	}
	_, err := acmd(t, "--host", "lab", "fanout", "new", "--on", "studio", "--run", "claude", "--", "go")
	errContains(t, err, "not both")
}
