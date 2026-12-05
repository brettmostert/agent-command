package daemon

import (
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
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
	for _, id := range []string{agy, shell} {
		if err := c.Call(ipc.OpSessionTranscript, ipc.TranscriptRequest{ID: id}, nil); codeOf(err) != ipc.CodeNotSupported {
			t.Errorf("%s: %v", id, err)
		}
	}
	if err := c.Call(ipc.OpSessionTranscript, ipc.TranscriptRequest{ID: "nope"}, nil); codeOf(err) != ipc.CodeNotFound {
		t.Errorf("an unknown session: %v", err)
	}
}
