package daemon

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/brettmostert/agent-command/internal/config"
	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/reconcile"
	"github.com/brettmostert/agent-command/internal/transcript"
)

func promptLine(text string) string {
	return fmt.Sprintf(`{"type":"user","message":{"role":"user","content":%q}}`+"\n", text)
}

func texts(t ipc.Transcript) string {
	var out []string
	for _, e := range t.Entries {
		out = append(out, e.Text)
	}
	return strings.Join(out, ",")
}

func TestTranscriptPagesFromTheEndAndFollows(t *testing.T) {
	p := testPaths(t)
	path := filepath.Join(t.TempDir(), "conv-1.jsonl")
	var lines string
	for i := 1; i <= 5; i++ {
		lines += promptLine(fmt.Sprint(i))
	}
	must(t, os.WriteFile(path, []byte(lines), 0o600))
	id := seedSession(t, p, &core.Session{ClaudeSessionID: "conv-1", HarnessKind: core.HarnessClaude,
		Status: core.StatusDone, TranscriptPath: path})
	start(t, p)
	c := dial(t, p)

	var page ipc.Transcript
	must(t, c.Call(ipc.OpSessionTranscript, ipc.TranscriptRequest{ID: id, Page: ipc.Page{Limit: 2}}, &page))
	if texts(page) != "4,5" || page.End != 5 || page.Conversation != "conv-1" || page.NextCursor == "" {
		t.Fatalf("the newest page: %s, end %d, conversation %q, next %q", texts(page), page.End, page.Conversation, page.NextCursor)
	}
	must(t, c.Call(ipc.OpSessionTranscript, ipc.TranscriptRequest{ID: id, Page: ipc.Page{Limit: 2, Cursor: page.NextCursor}}, &page))
	if texts(page) != "2,3" {
		t.Fatalf("the page before: %s", texts(page))
	}
	must(t, c.Call(ipc.OpSessionTranscript, ipc.TranscriptRequest{ID: id, Page: ipc.Page{Limit: 2, Cursor: page.NextCursor}}, &page))
	if texts(page) != "1" || page.NextCursor != "" {
		t.Fatalf("the first page: %s, next %q", texts(page), page.NextCursor)
	}

	// Following: nothing new, then what was added.
	var next ipc.Transcript
	must(t, c.Call(ipc.OpSessionTranscript, ipc.TranscriptRequest{ID: id, After: ptr(5)}, &next))
	if len(next.Entries) != 0 || next.End != 5 {
		t.Fatalf("nothing new: %s, end %d", texts(next), next.End)
	}
	f, err := os.OpenFile(path, os.O_APPEND|os.O_WRONLY, 0)
	must(t, err)
	_, err = f.WriteString(promptLine("6") + promptLine("7"))
	must(t, err)
	must(t, f.Close())
	must(t, c.Call(ipc.OpSessionTranscript, ipc.TranscriptRequest{ID: id, After: ptr(5), Page: ipc.Page{Limit: 1}}, &next))
	if texts(next) != "6" || next.End != 6 || next.Entries[0].Seq != 5 {
		t.Fatalf("one new, a page of one: %s, end %d", texts(next), next.End)
	}
	must(t, c.Call(ipc.OpSessionTranscript, ipc.TranscriptRequest{ID: id, After: ptr(next.End)}, &next))
	if texts(next) != "7" || next.End != 7 {
		t.Fatalf("the rest: %s, end %d", texts(next), next.End)
	}

	if err := c.Call(ipc.OpSessionTranscript, ipc.TranscriptRequest{ID: id, After: ptr(1), Page: ipc.Page{Cursor: "x"}}, nil); codeOf(err) != ipc.CodeBadRequest {
		t.Errorf("after with a cursor: %v", err)
	}
	if err := c.Call(ipc.OpSessionTranscript, ipc.TranscriptRequest{ID: id, Page: ipc.Page{Cursor: "nonsense"}}, nil); codeOf(err) != ipc.CodeBadRequest {
		t.Errorf("a cursor it didn't give: %v", err)
	}
}

func TestTranscriptIsForSessionsWithAnAgent(t *testing.T) {
	p := testPaths(t)
	path := filepath.Join(t.TempDir(), "c.jsonl")
	must(t, os.WriteFile(path, []byte(promptLine("hi")), 0o600))
	claude := seedSession(t, p, &core.Session{ClaudeSessionID: "c", HarnessKind: core.HarnessClaude, TranscriptPath: path,
		Status: core.StatusDone})
	fresh := seedSession(t, p, &core.Session{HarnessKind: core.HarnessClaude, Status: core.StatusStarting})
	agy := seedSession(t, p, &core.Session{HarnessKind: core.HarnessAntigravity, Status: core.StatusDone})
	shell := seedSession(t, p, &core.Session{HarnessKind: core.HarnessTerminal, Status: core.StatusUnknown})
	start(t, p)
	c := dial(t, p)

	var snap ipc.Snapshot
	must(t, c.Call(ipc.OpSnapshot, nil, &snap))
	for _, s := range snap.Sessions {
		if has, want := slices.Contains(s.Capabilities, core.CanTranscript), s.ID == claude; has != want {
			t.Errorf("%s (%s) has transcript: %v", s.ID, s.HarnessKind, has)
		}
	}
	var got ipc.Transcript
	must(t, c.Call(ipc.OpSessionTranscript, ipc.TranscriptRequest{ID: fresh}, &got))
	if len(got.Entries) != 0 || got.Entries == nil || got.Conversation != "" {
		t.Errorf("a session with no conversation yet: %+v", got)
	}
	// agy before its hooks gave a transcript: none yet, like a fresh Claude.
	must(t, c.Call(ipc.OpSessionTranscript, ipc.TranscriptRequest{ID: agy}, &got))
	if len(got.Entries) != 0 || got.Conversation != "" {
		t.Errorf("agy with no conversation yet: %+v", got)
	}
	if err := c.Call(ipc.OpSessionTranscript, ipc.TranscriptRequest{ID: shell}, nil); codeOf(err) != ipc.CodeNotSupported {
		t.Errorf("a terminal: %v", err)
	}
	if err := c.Call(ipc.OpSessionTranscript, ipc.TranscriptRequest{ID: "nope"}, nil); codeOf(err) != ipc.CodeNotFound {
		t.Errorf("an unknown session: %v", err)
	}
}

func writeSubagent(t *testing.T, conv, id, meta string) {
	t.Helper()
	dir := transcript.SubagentsDir(conv)
	must(t, os.MkdirAll(dir, 0o700))
	must(t, os.WriteFile(filepath.Join(dir, "agent-"+id+".jsonl"), []byte(
		`{"type":"user","isSidechain":true,"timestamp":"2026-12-01T10:00:00Z","message":{"role":"user","content":"look"}}`+"\n"), 0o600))
	if meta != "" {
		must(t, os.WriteFile(filepath.Join(dir, "agent-"+id+".meta.json"), []byte(meta), 0o600))
	}
}

func TestHooksKeepASessionsSubAgentsAndTheirTranscriptsReadable(t *testing.T) {
	d, clock, _ := notifyDaemon(t, config.Default().Notify)
	ctx := context.Background()
	conv := filepath.Join(t.TempDir(), "c1.jsonl")
	must(t, os.WriteFile(conv, []byte(promptLine("go")), 0o600))
	must(t, d.store.CreateSession(ctx, &core.Session{Kind: core.KindHosted, ClaudeSessionID: "c1", TranscriptPath: conv}))
	hook := func(name, extra string) {
		t.Helper()
		*clock = clock.Add(time.Second)
		must(t, d.ApplyHook(ctx, hookEvent(name, `{"session_id":"c1","transcript_path":`+jsonString(conv)+extra+`}`, *clock, ipc.HookContext{})))
	}
	subs := func() []core.Subagent {
		t.Helper()
		snap, err := d.snapshot(ctx, "")
		must(t, err)
		return snap.Sessions[0].Subagents
	}
	id := func() string { s, _ := d.snapshot(ctx, ""); return s.Sessions[0].ID }()

	hook("UserPromptSubmit", `,"prompt":"go"`)
	if s := subs(); len(s) != 0 {
		t.Fatalf("before any: %+v", s)
	}
	writeSubagent(t, conv, "a1", `{"agentType":"Explore","description":"Look at auth","toolUseId":"toolu_1"}`)
	hook("PreToolUse", `,"tool_name":"Read"`) // not a hook that reads them
	if s := subs(); len(s) != 0 {
		t.Fatalf("read on a tool: %+v", s)
	}
	hook("SubagentStart", `,"agent_id":"a1"`)
	if s := subs(); len(s) != 1 || s[0].ID != "a1" || s[0].Status != core.SubagentRunning || s[0].Description != "Look at auth" {
		t.Fatalf("started: %+v", s)
	}
	writeSubagent(t, conv, "a1", `{"agentType":"Explore","description":"Look at auth","toolUseId":"toolu_1","finished":true}`)
	writeSubagent(t, conv, "b2", `{"description":"Fix it"}`)
	hook("SubagentStop", `,"agent_id":"a1"`)
	if s := subs(); len(s) != 2 || s[0].Status != core.SubagentDone || s[1].Status != core.SubagentRunning {
		t.Fatalf("one done: %+v", s)
	}

	// Its own transcript names them; each has its own.
	var got ipc.Transcript
	got, err := d.transcript(ctx, ipc.TranscriptRequest{ID: id})
	must(t, err)
	if len(got.Subagents) != 2 || texts(got) != "go" {
		t.Fatalf("the session's: %+v", got)
	}
	got, err = d.transcript(ctx, ipc.TranscriptRequest{ID: id, Agent: "a1"})
	must(t, err)
	if texts(got) != "look" || got.Conversation != "a1" || got.Subagents != nil {
		t.Fatalf("a1's: %+v", got)
	}
	var coded *codedError
	if _, err := d.transcript(ctx, ipc.TranscriptRequest{ID: id, Agent: "zz"}); !errors.As(err, &coded) || coded.code != ipc.CodeNotFound {
		t.Errorf("a sub-agent it doesn't have: %v", err)
	}

	// Once Claude ends, nothing is running.
	hook("SessionEnd", `,"reason":"exit"`)
	if s := subs(); len(s) != 2 || s[1].Status != core.SubagentStopped {
		t.Fatalf("ended: %+v", s)
	}
	// A new conversation has none of them.
	conv2 := filepath.Join(filepath.Dir(conv), "c2.jsonl")
	*clock = clock.Add(time.Second)
	must(t, d.ApplyHook(ctx, hookEvent("SessionStart", `{"session_id":"c2","source":"clear","transcript_path":`+jsonString(conv2)+`}`, *clock, ipc.HookContext{HostSession: id})))
	if s := subs(); len(s) != 0 {
		t.Fatalf("a new conversation: %+v", s)
	}
}

// jsonString is s as a JSON string: a Windows path's backslashes escaped.
func jsonString(s string) string {
	b, _ := json.Marshal(s)
	return string(b)
}

func TestAnAntigravitySessionsTranscriptComesFromItsHooks(t *testing.T) {
	d, clock, _ := notifyDaemon(t, config.Default().Notify)
	ctx := context.Background()
	logs := filepath.Join(t.TempDir(), "brain", "conv-9", ".system_generated", "logs")
	must(t, os.MkdirAll(logs, 0o700))
	path := filepath.Join(logs, "transcript.jsonl")
	must(t, os.WriteFile(path, []byte(`{"step_index":1,"type":"USER_INPUT","content":"<USER_REQUEST>fix it</USER_REQUEST>"}`+"\n"), 0o600))
	s := &core.Session{Kind: core.KindHosted, HarnessKind: core.HarnessAntigravity, Status: core.StatusStarting}
	must(t, d.store.CreateSession(ctx, s))
	hook := func(event string) {
		t.Helper()
		*clock = clock.Add(time.Second)
		payload := `{"conversationId":"conv-9","cwd":"/w","transcriptPath":` + jsonString(path) + `,"lastUserInput":"fix it"}`
		must(t, d.ApplyHook(ctx, hookEvent(core.AntigravityHookPrefix+event, payload, *clock, ipc.HookContext{HostSession: s.ID})))
	}
	hook("SessionStart")
	hook("PreInvocation") // busy

	snap, err := d.snapshot(ctx, "")
	must(t, err)
	if row := snap.Sessions[0]; !slices.Contains(row.Capabilities, core.CanTranscript) || len(row.Subagents) != 0 {
		t.Fatalf("the session: %+v", row)
	}
	got, err := d.transcript(ctx, ipc.TranscriptRequest{ID: s.ID})
	must(t, err)
	if texts(got) != "fix it" || got.Conversation != "conv-9" {
		t.Fatalf("its transcript: %+v", got)
	}
	var coded *codedError
	if _, err := d.transcript(ctx, ipc.TranscriptRequest{ID: s.ID, Agent: "a1"}); !errors.As(err, &coded) || coded.code != ipc.CodeNotFound {
		t.Errorf("a sub-agent of agy's: %v", err)
	}

	// Claude's interrupt marker in agy's transcript is only text: it stays busy.
	tail := reconcile.NewTailer()
	_, err = d.tailOnce(ctx, tail)
	must(t, err)
	f, err := os.OpenFile(path, os.O_APPEND|os.O_WRONLY, 0)
	must(t, err)
	_, err = f.WriteString(`{"step_index":2,"type":"PLANNER_RESPONSE","content":"[Request interrupted by user]"}` + "\n")
	must(t, err)
	must(t, f.Close())
	changed, err := d.tailOnce(ctx, tail)
	must(t, err)
	if after, _ := d.store.Session(ctx, s.ID); changed || after.Status != core.StatusBusy {
		t.Errorf("after the marker: changed %v, %s", changed, after.Status)
	}
}

// A transcript bigger than one message comes in pages that each fit, from the
// end and when following, and every entry comes once.
func TestALongTranscriptComesInPagesThatFit(t *testing.T) {
	p := testPaths(t)
	path := filepath.Join(t.TempDir(), "conv-1.jsonl")
	const n = 60 // 60 KiB each: about 3.6 MiB in all
	var lines strings.Builder
	for i := range n {
		lines.WriteString(promptLine(fmt.Sprintf("%02d %s", i, strings.Repeat("x", 60<<10))))
	}
	must(t, os.WriteFile(path, []byte(lines.String()), 0o600))
	id := seedSession(t, p, &core.Session{ClaudeSessionID: "conv-1", HarnessKind: core.HarnessClaude,
		Status: core.StatusDone, TranscriptPath: path})
	start(t, p)
	c := dial(t, p)

	var seqs []int
	req := ipc.TranscriptRequest{ID: id, Page: ipc.Page{Limit: ipc.PageMax}}
	for pages := 0; ; pages++ {
		var page ipc.Transcript
		must(t, c.Call(ipc.OpSessionTranscript, req, &page))
		if pages == 0 && len(page.Entries) == n {
			t.Fatal("the whole transcript came in one page")
		}
		got := make([]int, 0, len(page.Entries))
		for _, e := range page.Entries {
			got = append(got, e.Seq)
		}
		seqs = append(got, seqs...)
		if req.Cursor = page.NextCursor; req.Cursor == "" {
			break
		}
	}
	if len(seqs) != n || seqs[0] != 0 || seqs[n-1] != n-1 {
		t.Fatalf("from the end: %v", seqs)
	}

	end, followed := 0, 0
	for end < n {
		var next ipc.Transcript
		must(t, c.Call(ipc.OpSessionTranscript, ipc.TranscriptRequest{ID: id, After: ptr(end), Page: ipc.Page{Limit: ipc.PageMax}}, &next))
		if len(next.Entries) == 0 || next.Entries[0].Seq != end || next.End != end+len(next.Entries) {
			t.Fatalf("following from %d: %d entries, end %d", end, len(next.Entries), next.End)
		}
		end, followed = next.End, followed+len(next.Entries)
	}
	if followed != n {
		t.Errorf("followed %d entries, want %d", followed, n)
	}
}
