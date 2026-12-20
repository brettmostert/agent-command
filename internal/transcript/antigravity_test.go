package transcript

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

func TestAntigravityReadsWhatYouAndTheAgentDid(t *testing.T) {
	var r Reader
	got, err := r.Antigravity("testdata/agy.jsonl")
	if err != nil {
		t.Fatal(err)
	}
	want := []string{
		"prompt | fix the auth bug",
		"tool | run_command | agy-2-0 | go test ./internal/remote",
		"result | agy-2-0 | ok  internal/remote  1.2s",
		"reply | I'll read the **token** check.",
		"tool | read_file | agy-4-0 | /w/auth.go",
		"tool | mcp_linear_get | agy-4-1 | PAN-1",
		"result | agy-4-0 | package remote",
		"result | agy-4-1 | not found | error",
		"note | " + noteSkipped,
		"reply | Fixed.",
	}
	if g := briefs(got); strings.Join(g, "\n") != strings.Join(want, "\n") {
		t.Fatalf("entries:\n%s\nwant:\n%s", strings.Join(g, "\n"), strings.Join(want, "\n"))
	}
	if !got[0].Time.Equal(time.Date(2026, 12, 1, 10, 0, 1, 0, time.UTC)) {
		t.Errorf("the prompt's time: %v", got[0].Time)
	}
	if !strings.Contains(got[1].Input, `"CommandLine": "go test ./internal/remote"`) {
		t.Errorf("the input: %q", got[1].Input)
	}
}

// agyLogs is a conversation's logs folder as agy lays it out.
func agyLogs(t *testing.T) string {
	t.Helper()
	dir := filepath.Join(t.TempDir(), "brain", "conv-9", ".system_generated", "logs")
	if err := os.MkdirAll(dir, 0o700); err != nil {
		t.Fatal(err)
	}
	return dir
}

func TestAntigravityPrefersTheFullTranscript(t *testing.T) {
	dir := agyLogs(t)
	plain := filepath.Join(dir, "transcript.jsonl")
	// transcript.jsonl has a tool's arguments as text.
	write(t, plain, `{"step_index":1,"type":"PLANNER_RESPONSE","tool_calls":[{"name":"run_command","args":"{\"CommandLine\":\"ls\"}"}]}`+"\n")
	if !IsAntigravity(plain) || AntigravityConversation(plain) != "conv-9" || AntigravityFull(plain) != plain {
		t.Fatalf("%q: %v %q %q", plain, IsAntigravity(plain), AntigravityConversation(plain), AntigravityFull(plain))
	}
	var r Reader
	got, _ := r.Antigravity(plain)
	if g := briefs(got); len(g) != 1 || g[0] != "tool | run_command | agy-1-0 | ls" {
		t.Fatalf("the plain one: %v", g)
	}
	full := filepath.Join(dir, "transcript_full.jsonl")
	write(t, full, `{"step_index":1,"type":"PLANNER_RESPONSE","tool_calls":[{"name":"run_command","args":{"CommandLine":"ls -la"}}]}`+"\n")
	got, _ = r.Antigravity(plain)
	if g := briefs(got); len(g) != 1 || g[0] != "tool | run_command | agy-1-0 | ls -la" {
		t.Fatalf("the full one: %v", g)
	}
	for _, p := range []string{"/w/c.jsonl", "/w/logs/transcript.jsonl", "/w/.system_generated/logs/other.jsonl"} {
		if IsAntigravity(p) {
			t.Errorf("%s is taken for agy's", p)
		}
	}
}

func TestAntigravityTiesResultsToCallsAcrossReads(t *testing.T) {
	path := filepath.Join(agyLogs(t), "transcript.jsonl")
	write(t, path, `{"step_index":1,"type":"PLANNER_RESPONSE","tool_calls":[{"name":"read_file","args":{"Path":"a"}}]}`+"\n")
	var r Reader
	if got, _ := r.Antigravity(path); len(got) != 1 {
		t.Fatalf("got %v", briefs(got))
	}
	appendTo(t, path, `{"step_index":2,"type":"GENERIC","status":"INVALID","content":"Created At: x\nCompleted At: y\nbad args"}`+"\n")
	got, _ := r.Antigravity(path)
	if g := briefs(got); len(g) != 2 || g[1] != "result | agy-1-0 | bad args | error" {
		t.Fatalf("after the result: %v", g)
	}
}

func TestIsAntigravitySubagent(t *testing.T) {
	mainPath := filepath.Join(agyLogs(t), "transcript.jsonl")
	write(t, mainPath, `{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","content":"<USER_REQUEST>\nhi\n</USER_REQUEST>"}`+"\n")
	if IsAntigravitySubagent(mainPath) {
		t.Error("main conversation marked as subagent")
	}

	subPath := filepath.Join(agyLogs(t), "transcript.jsonl")
	write(t, subPath, `{"step_index":0,"source":"SYSTEM","type":"SYSTEM_MESSAGE","content":"The following is a <SYSTEM_MESSAGE>"}`+"\n")
	if !IsAntigravitySubagent(subPath) {
		t.Error("subagent transcript not detected")
	}

	if IsAntigravitySubagent("/tmp/not-antigravity.jsonl") {
		t.Error("non-Antigravity path marked as subagent")
	}
}

func TestLastAntigravityReply(t *testing.T) {
	path := filepath.Join(agyLogs(t), "transcript.jsonl")
	write(t, path, strings.Join([]string{
		`{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","content":"<USER_REQUEST>\nfirst\n</USER_REQUEST>"}`,
		`{"step_index":1,"type":"PLANNER_RESPONSE","content":"Earlier reply."}`,
		`{"step_index":2,"source":"USER_EXPLICIT","type":"USER_INPUT","content":"<USER_REQUEST>\nsecond\n</USER_REQUEST>"}`,
	}, "\n")+"\n")

	var r Reader
	// After a new prompt with no reply yet, never return the previous turn's reply.
	if got, ok := r.LastAntigravityReply(path); ok {
		t.Fatalf("before turn 2 reply: got %q, want none", got)
	}

	// Once turn 2 writes its multi-section reply, return the full Markdown.
	appendTo(t, path, `{"step_index":3,"type":"PLANNER_RESPONSE","content":"Summary:\n\n### 1. Details\nAll done."}`+"\n")
	got, ok := r.LastAntigravityReply(path)
	if !ok || got != "Summary:\n\n### 1. Details\nAll done." {
		t.Fatalf("got (%q, %v), want full reply", got, ok)
	}
}
