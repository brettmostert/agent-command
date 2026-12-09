package daemon

import (
	"os"
	"testing"
	"time"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/paths"
)

// heldPrompt is the first prompt session id is waiting to be sent ("" for none).
func heldPrompt(p paths.Paths, id string) string {
	b, _ := os.ReadFile(p.HeldPrompt(id))
	return string(b)
}

const typedGo = "\x1b[200~fix the\nlogin bug\x1b[201~|\r"

// A new Claude session starts without its prompt: Claude may open on its trust
// dialog first, where a prompt would be lost. Its first hook comes once it's
// past that, and the prompt is typed in then, once.
func TestClaudeGetsItsFirstPromptWhenReady(t *testing.T) {
	sessionsHere(t)
	p := testPaths(t)
	fh, typed := &fakeHosts{paths: p}, &sent{}
	start(t, p, func(c *Config) { c.Hosts, c.SendToHost = fh, typed.send })
	c := dial(t, p)
	s := newSess(t, c, ipc.NewRequest{Cwd: "/w/api", Prompt: "fix the\x1b\nlogin bug"})
	if r := fh.requests(); len(r) != 1 || r[0].Prompt != "" {
		t.Fatalf("the host was given the prompt: %+v", r)
	}
	if typed.all() != "" {
		t.Fatalf("typed %q before Claude was ready", typed.all())
	}

	start := `{"session_id":"` + s.ClaudeSessionID + `","source":"startup","cwd":"/w/api","transcript_path":"/t"}`
	must(t, c.Call(ipc.OpEvent, hookEvent("SessionStart", start, time.Now(), ipc.HookContext{HostSession: s.ID}), nil))
	if typed.all() != typedGo {
		t.Fatalf("typed %q, want %q", typed.all(), typedGo)
	}
	if heldPrompt(p, s.ID) != "" {
		t.Error("the prompt is still held")
	}
	// A later start (after /clear) types nothing more.
	cleared := `{"session_id":"` + s.ClaudeSessionID + `","source":"clear","cwd":"/w/api","transcript_path":"/t"}`
	must(t, c.Call(ipc.OpEvent, hookEvent("SessionStart", cleared, time.Now(), ipc.HookContext{HostSession: s.ID}), nil))
	if typed.all() != typedGo {
		t.Errorf("typed %q after a second start", typed.all())
	}
}

// agy reports its trust dialog as a block, then idle once you've trusted the
// folder: the prompt is typed in then, once.
func TestAntigravityGetsItsFirstPromptWhenReady(t *testing.T) {
	sessionsHere(t)
	p := testPaths(t)
	fh, fa, typed := &fakeHosts{paths: p}, &fakeAgent{}, &sent{}
	start(t, p, func(c *Config) {
		c.Hosts, c.FrontEvery, c.HostAgent, c.SendToHost = fh, 20*time.Millisecond, fa.get, typed.send
	})
	c := dial(t, p)
	s := newSess(t, c, ipc.NewRequest{Cwd: "/w/api", HarnessKind: core.HarnessAntigravity, Prompt: "fix the\nlogin bug"})
	if r := fh.requests(); len(r) != 1 || r[0].Prompt != "" {
		t.Fatalf("the host was given the prompt: %+v", r)
	}

	fa.report("blocked", "permission", "Trust this folder?")
	waitFor(t, "the trust dialog", func() bool { return sessionByID(t, c, s.ID).Status == core.StatusWaiting })
	if typed.all() != "" {
		t.Fatalf("typed %q into the trust dialog", typed.all())
	}
	fa.report("idle", "", "")
	waitFor(t, "the prompt", func() bool { return typed.all() == typedGo })
	fa.report("idle", "", "")
	time.Sleep(100 * time.Millisecond)
	if typed.all() != typedGo || heldPrompt(p, s.ID) != "" {
		t.Errorf("typed %q, held %q", typed.all(), heldPrompt(p, s.ID))
	}
}

// A deleted session's held prompt goes with it.
func TestADeletedSessionDropsItsPrompt(t *testing.T) {
	sessionsHere(t)
	p := testPaths(t)
	fh := &fakeHosts{paths: p}
	start(t, p, func(c *Config) { c.Hosts = fh })
	c := dial(t, p)
	s := newSess(t, c, ipc.NewRequest{Cwd: "/w/api", Prompt: "go"})
	if heldPrompt(p, s.ID) != "go" {
		t.Fatal("no prompt held")
	}
	mutate(t, c, ipc.Mutation{Kind: ipc.MutArchive, Targets: ipc.Here(s.ID)})
	mutate(t, c, ipc.Mutation{Kind: ipc.MutPurge, Targets: ipc.Here(s.ID)})
	if _, err := os.Stat(p.HeldPrompt(s.ID)); !os.IsNotExist(err) {
		t.Errorf("held prompt left behind: %v", err)
	}
}
