package transcript

import (
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/brettmostert/agent-command/internal/core"
)

// subagent writes a sub-agent's transcript, and its meta file when meta isn't "".
func subagent(t *testing.T, conv, id, first, meta string) string {
	t.Helper()
	dir := SubagentsDir(conv)
	if err := os.MkdirAll(dir, 0o700); err != nil {
		t.Fatal(err)
	}
	path := filepath.Join(dir, "agent-"+id+".jsonl")
	write(t, path, first+"\n")
	if meta != "" {
		write(t, filepath.Join(dir, "agent-"+id+".meta.json"), meta)
	}
	return path
}

func sidechain(text, at string) string {
	return `{"type":"user","isSidechain":true,"timestamp":"` + at + `","message":{"role":"user","content":"` + text + `"}}`
}

func TestClaudeSubagentsListsAConversationsSubAgentsOldestFirst(t *testing.T) {
	conv := filepath.Join(t.TempDir(), "conv-1.jsonl")
	write(t, conv, prompt("go")+"\n")
	if got, err := ClaudeSubagents(conv); err != nil || len(got) != 0 {
		t.Fatalf("no folder: %v, %v", got, err)
	}
	subagent(t, conv, "b2", sidechain("review", "2026-12-01T10:05:00Z"),
		`{"agentType":"Explore","description":"Review the\nauth code","toolUseId":"toolu_2"}`)
	subagent(t, conv, "a1", sidechain("fix", "2026-12-01T10:01:00Z"),
		`{"agentType":"general-purpose","description":"Fix the bug","toolUseId":"toolu_1","finished":true}`)
	subagent(t, conv, "c3", sidechain("stop", "2026-12-01T10:09:00Z"), `{"description":"Stopped","finished":true,"stoppedByUser":true}`)
	subagent(t, conv, "d4", sidechain("new", "2026-12-01T10:10:00Z"), "") // its meta isn't written yet
	subagent(t, conv, "e5", sidechain("odd", "2026-12-01T10:11:00Z"), "not json")
	write(t, filepath.Join(SubagentsDir(conv), "agent-bad name.jsonl"), "")

	got, err := ClaudeSubagents(conv)
	if err != nil {
		t.Fatal(err)
	}
	want := []core.Subagent{
		{ID: "a1", Description: "Fix the bug", Type: "general-purpose", Status: core.SubagentDone, ToolID: "toolu_1",
			StartedAt: time.Date(2026, 12, 1, 10, 1, 0, 0, time.UTC)},
		{ID: "b2", Description: "Review the auth code", Type: "Explore", Status: core.SubagentRunning, ToolID: "toolu_2",
			StartedAt: time.Date(2026, 12, 1, 10, 5, 0, 0, time.UTC)},
		{ID: "c3", Description: "Stopped", Status: core.SubagentStopped, StartedAt: time.Date(2026, 12, 1, 10, 9, 0, 0, time.UTC)},
		{ID: "d4", Status: core.SubagentRunning, StartedAt: time.Date(2026, 12, 1, 10, 10, 0, 0, time.UTC)},
		{ID: "e5", Status: core.SubagentRunning, StartedAt: time.Date(2026, 12, 1, 10, 11, 0, 0, time.UTC)},
	}
	if len(got) != len(want) {
		t.Fatalf("got %+v", got)
	}
	for i := range want {
		if g := got[i]; g.ID != want[i].ID || g.Description != want[i].Description || g.Type != want[i].Type ||
			g.Status != want[i].Status || g.ToolID != want[i].ToolID || !g.StartedAt.Equal(want[i].StartedAt) {
			t.Errorf("%d: got %+v, want %+v", i, g, want[i])
		}
	}
}

func TestASubAgentWithNoTimeStartsWhenItsFileWasWritten(t *testing.T) {
	conv := filepath.Join(t.TempDir(), "c.jsonl")
	path := subagent(t, conv, "x", `{"type":"user"}`, "")
	at := time.Date(2026, 12, 2, 8, 0, 0, 0, time.UTC)
	if err := os.Chtimes(path, at, at); err != nil {
		t.Fatal(err)
	}
	got, _ := ClaudeSubagents(conv)
	if len(got) != 1 || !got[0].StartedAt.Equal(at) {
		t.Fatalf("got %+v", got)
	}
	if !started(filepath.Join(t.TempDir(), "gone")).IsZero() {
		t.Error("a missing file has a time")
	}
}

func TestClaudeAgentReadsOnlyTheSubAgentsLines(t *testing.T) {
	conv := filepath.Join(t.TempDir(), "conv-1.jsonl")
	path := subagent(t, conv, "a1", sidechain("look at auth", "2026-12-01T10:01:00Z"), "")
	appendTo(t, path, `{"type":"assistant","isSidechain":true,"message":{"role":"assistant","content":[{"type":"text","text":"Found it."}]}}`+"\n")
	var r Reader
	got, err := r.ClaudeAgent(path)
	if g := briefs(got); err != nil || len(g) != 2 || g[0] != "prompt | look at auth" || g[1] != "reply | Found it." {
		t.Fatalf("sub-agent: %v, %v", g, err)
	}
	// The same file read as a session's own transcript has none of them.
	if got, _ := r.Claude(path); len(got) != 0 {
		t.Fatalf("as a session's: %v", briefs(got))
	}
	if p, err := SubagentPath(conv, "a1"); err != nil || p != path {
		t.Errorf("path: %q, %v", p, err)
	}
	for _, id := range []string{"../x", "", "a/b"} {
		if _, err := SubagentPath(conv, id); err == nil {
			t.Errorf("%q is taken for an id", id)
		}
	}
}
