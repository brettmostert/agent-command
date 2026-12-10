package daemon

import (
	"context"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/transcript"
)

// worn is a Claude session that ran out: done, with a transcript, in group.
func worn(t *testing.T, d *Daemon, groupID string) *core.Session {
	t.Helper()
	ctx := context.Background()
	s, err := d.newSession(ctx, ipc.NewRequest{Cwd: t.TempDir(), HarnessKind: core.HarnessClaude, GroupID: groupID, Name: "fix login"})
	must(t, err)
	s.Status = core.StatusDone
	s.TranscriptPath = filepath.Join(t.TempDir(), s.ClaudeSessionID+".jsonl")
	must(t, os.WriteFile(s.TranscriptPath, []byte("{}\n"), 0o600))
	must(t, d.store.UpdateSession(ctx, s))
	return s
}

// A new session takes over in the harness asked for: in the old one's folder
// and group, beside it in a set, under its name numbered, with a prompt that
// says how to read its transcript.
func TestTakeOverStartsASessionBesideTheOldOne(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	g, err := d.store.CreateGroup(ctx, "", "work", "")
	must(t, err)
	from := worn(t, d, g.ID)

	got, err := d.takeOver(ctx, ipc.TakeOverRequest{From: from.ID, HarnessKind: core.HarnessAntigravity})
	must(t, err)
	if got.ID == from.ID || got.HarnessKind != core.HarnessAntigravity || got.Cwd != from.Cwd || got.GroupID != g.ID {
		t.Fatalf("the taker %+v", got)
	}
	if got.Name != "fix login - 2" || got.Description != `Takes over from "fix login"` {
		t.Errorf("name %q, description %q", got.Name, got.Description)
	}
	if got.SetID == "" {
		t.Error("it isn't in a set with the old session")
	} else if old, _ := d.store.Session(ctx, from.ID); old.SetID != got.SetID {
		t.Errorf("sets %q and %q", old.SetID, got.SetID)
	}
	prompt, err := os.ReadFile(d.cfg.Paths.HeldPrompt(got.ID))
	must(t, err)
	for _, want := range []string{"Read its transcript first: " + from.TranscriptPath, "Change nothing until I say yes"} {
		if !strings.Contains(string(prompt), want) {
			t.Errorf("the prompt has no %q:\n%s", want, prompt)
		}
	}
}

// A session you have takes over: the prompt is typed in.
func TestTakeOverIntoASessionYouHaveTypesThePrompt(t *testing.T) {
	d, _, _, keys := jobDaemon(t)
	ctx := context.Background()
	from := worn(t, d, "")
	into, err := d.newSession(ctx, ipc.NewRequest{Cwd: from.Cwd, HarnessKind: core.HarnessAntigravity})
	must(t, err)
	into.Status = core.StatusDone
	must(t, d.store.UpdateSession(ctx, into))

	got, err := d.takeOver(ctx, ipc.TakeOverRequest{From: from.ID, Into: into.ID})
	must(t, err)
	if got.ID != into.ID {
		t.Fatalf("the taker %+v", got)
	}
	typed := strings.Join(keys.keys[into.ID], "")
	if !strings.HasPrefix(typed, "\x1b[200~Take over from another session.") || !strings.Contains(typed, from.TranscriptPath) {
		t.Errorf("typed %q", typed)
	}
}

// What can't be taken over, or can't take over, says why.
func TestTakeOverSaysWhyNot(t *testing.T) {
	d, _, _, _ := jobDaemon(t)
	ctx := context.Background()
	from := worn(t, d, "")
	fresh, err := d.newSession(ctx, ipc.NewRequest{Cwd: from.Cwd, HarnessKind: core.HarnessClaude})
	must(t, err)
	busy, err := d.newSession(ctx, ipc.NewRequest{Cwd: from.Cwd, HarnessKind: core.HarnessClaude})
	must(t, err)
	busy.Status = core.StatusBusy
	must(t, d.store.UpdateSession(ctx, busy))
	shell, err := d.newSession(ctx, ipc.NewRequest{Cwd: from.Cwd, HarnessKind: core.HarnessTerminal})
	must(t, err)

	for _, c := range []struct {
		name string
		req  ipc.TakeOverRequest
		want string
	}{
		{"no from", ipc.TakeOverRequest{HarnessKind: core.HarnessClaude}, "say which session"},
		{"unknown", ipc.TakeOverRequest{From: "nope"}, "no session nope"},
		{"a terminal", ipc.TakeOverRequest{From: shell.ID}, "is a terminal"},
		{"no transcript", ipc.TakeOverRequest{From: fresh.ID}, "has no transcript yet"},
		{"itself", ipc.TakeOverRequest{From: from.ID, Into: from.ID}, "from itself"},
		{"busy", ipc.TakeOverRequest{From: from.ID, Into: busy.ID}, "it's busy"},
		{"both", ipc.TakeOverRequest{From: from.ID, Into: busy.ID, HarnessKind: core.HarnessClaude}, "not both"},
		{"into a terminal's harness", ipc.TakeOverRequest{From: from.ID, HarnessKind: core.HarnessTerminal}, "a terminal can't take over"},
	} {
		if _, err := d.takeOver(ctx, c.req); err == nil || !strings.Contains(err.Error(), c.want) {
			t.Errorf("%s: %v, want %q", c.name, err, c.want)
		}
	}
}

// The prompt lists what the old session left that's there: its description,
// sub-agents, screen, the harness's files and its workspace's links.
func TestTakeOverPromptListsWhatTheSessionLeft(t *testing.T) {
	s := &core.Session{ID: "abc", Name: "fix login", Cwd: "/w", HarnessKind: core.HarnessClaude, Description: "the OAuth bug",
		TranscriptPath: "/p/c0.jsonl", Subagents: []core.Subagent{{ID: "a1", Description: "find the callers"}, {ID: "a2", Type: "Explore"}, {ID: "../x"}}}
	got := takeOverPrompt(handover{
		from: s, screen: true,
		stored:    []transcript.Stored{{What: "Claude's notes on this project (its memory)", Path: "/p/memory"}},
		workspace: &core.Workspace{Name: "Auth", Description: "Login work", Links: []core.Link{{Name: "PAN-1", URL: "https://l/1"}, {URL: "https://doc"}}},
	})
	for _, want := range []string{
		`The session: "fix login" (acmd session abc), Claude Code, in /w.`,
		"Its description: the OAuth bug",
		"Read its transcript first: /p/c0.jsonl\n",
		`- Its sub-agent "find the callers"'s transcript: ` + filepath.FromSlash("/p/c0/subagents/agent-a1.jsonl"),
		`- Its sub-agent "Explore"'s transcript: ` + filepath.FromSlash("/p/c0/subagents/agent-a2.jsonl"),
		"- Its last screen, which shows where it stopped: `acmd screen abc --lines 60`",
		"- Claude's notes on this project (its memory): /p/memory",
		`- Its workspace, "Auth": Login work. Its links: PAN-1 https://l/1, https://doc`,
		"4. Ask me whether to continue where it left off.",
	} {
		if !strings.Contains(got, want) {
			t.Errorf("the prompt has no %q:\n%s", want, got)
		}
	}

	if strings.Contains(got, "acmd transcript") || strings.Contains(got, "../x") {
		t.Errorf("the prompt reads transcripts through acmd, or names a sub-agent that isn't one:\n%s", got)
	}

	bare := takeOverPrompt(handover{from: &core.Session{ID: "abc", Cwd: "/w", HarnessKind: core.HarnessAntigravity, TranscriptPath: "/t"}})
	if strings.Contains(bare, "what else it left") || strings.Contains(bare, "Its description") || !strings.Contains(bare, "Antigravity CLI") {
		t.Errorf("with nothing left beside the transcript:\n%s", bare)
	}
}
