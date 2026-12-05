package cli

import (
	"cmp"
	"encoding/json"
	"errors"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/transcript"
)

// fakeTranscript serves a transcript as the daemon does, two entries a
// page, and records what it was asked.
type fakeTranscript struct {
	mu           sync.Mutex
	entries      []transcript.Entry
	conversation string
	asked        []ipc.TranscriptRequest
	// follows answers the calls with After, in turn: entries added before
	// it, or an error.
	follows []func(*fakeTranscript) error
}

func (f *fakeTranscript) serve(data json.RawMessage) (any, error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	var r ipc.TranscriptRequest
	if err := json.Unmarshal(data, &r); err != nil {
		return nil, err
	}
	f.asked = append(f.asked, r)
	size := min(cmp.Or(r.Limit, ipc.PageSize), 2)
	out := ipc.Transcript{ID: r.ID, Conversation: f.conversation, Entries: []transcript.Entry{}}
	if r.After != nil {
		if len(f.follows) > 0 {
			next := f.follows[0]
			f.follows = f.follows[1:]
			if err := next(f); err != nil {
				return nil, err
			}
			out.Conversation = f.conversation
		}
		from := min(*r.After, len(f.entries))
		if out.Conversation != r.ID+"-conv" { // a new conversation: as asked
			from = 0
		}
		to := min(from+size, len(f.entries))
		out.Entries, out.End = f.entries[from:to], to
		return out, nil
	}
	to := len(f.entries)
	if r.Cursor != "" {
		to, _ = ipc.Page{Cursor: r.Cursor}.Offset()
	}
	from := max(0, to-size)
	out.Entries, out.End = f.entries[from:to], len(f.entries)
	if from > 0 {
		out.NextCursor = ipc.OffsetCursor(from)
	}
	return out, nil
}

func (f *fakeTranscript) add(es ...transcript.Entry) {
	for _, e := range es {
		e.Seq = len(f.entries)
		f.entries = append(f.entries, e)
	}
}

func transcriptDaemon(t *testing.T) (*fakeDaemon, *fakeTranscript) {
	f := newFakeDaemon(t)
	f.reply(ipc.OpSnapshot, ipc.Snapshot{Sessions: ipc.SessionsOf([]*core.Session{
		{ID: "s1", Name: "api", Kind: core.KindHosted, HarnessKind: core.HarnessClaude, Status: core.StatusDone},
		{ID: "h1", Name: "web", Kind: core.KindHosted, HarnessKind: core.HarnessClaude, Status: core.StatusDone, Host: "studio"},
	})})
	ft := &fakeTranscript{conversation: "s1-conv"}
	ft.add(
		transcript.Entry{Kind: transcript.KindPrompt, Text: "fix the auth bug"},
		transcript.Entry{Kind: transcript.KindReply, Text: "Looking."},
		transcript.Entry{Kind: transcript.KindTool, Tool: "Bash", ToolID: "t1", Summary: "go test ./...", Input: "{\n  \"command\": \"go test ./...\"\n}"},
		transcript.Entry{Kind: transcript.KindResult, ToolID: "t1", Text: "ok\nall good"},
		transcript.Entry{Kind: transcript.KindTool, Tool: "Read", ToolID: "t2", Summary: "/w/a.go"},
		transcript.Entry{Kind: transcript.KindResult, ToolID: "t2", Text: "no such file\nat all", Error: true},
		transcript.Entry{Kind: transcript.KindNote, Text: "Interrupted"},
		transcript.Entry{Kind: transcript.KindReply, Text: "Fixed.", Cut: true},
		transcript.Entry{Kind: "from-a-newer-acmd", Text: "?"},
	)
	f.handle(ipc.OpSessionTranscript, ft.serve)
	return f, ft
}

func TestTranscriptPrintsTheWholeConversation(t *testing.T) {
	_, ft := transcriptDaemon(t)
	out := mustRun(t, "transcript", "s1")
	want := "\nYou: fix the auth bug\n" +
		"\nClaude: Looking.\n" +
		"  › Bash: go test ./...\n" +
		"  › Read: /w/a.go\n" +
		"    ✗ no such file\n" +
		"  — Interrupted\n" +
		"\nClaude: Fixed.\n  (cut: it was longer)\n"
	if out != want {
		t.Errorf("transcript:\n%s\nwant:\n%s", out, want)
	}
	if len(ft.asked) != 5 { // nine entries, two a page
		t.Errorf("asked %d times: %+v", len(ft.asked), ft.asked)
	}

	out = mustRun(t, "transcript", "s1", "--full", "--lines", "7")
	want = "  › Bash: go test ./...\n" +
		"      {\n        \"command\": \"go test ./...\"\n      }\n" +
		"      → ok\n        all good\n" +
		"  › Read: /w/a.go\n" +
		"      ✗ no such file\n        at all\n" +
		"  — Interrupted\n" +
		"\nClaude: Fixed.\n  (cut: it was longer)\n"
	if out != want {
		t.Errorf("--full --lines 7:\n%s\nwant:\n%s", out, want)
	}
	if _, err := acmd(t, "transcript", "s1", "--lines", "-1"); err == nil || !strings.Contains(err.Error(), "--lines") {
		t.Errorf("--lines -1: %v", err)
	}
}

func TestTranscriptAsJSON(t *testing.T) {
	transcriptDaemon(t)
	// The daemon's answer, its pages joined: every entry, oldest first.
	out := mustRun(t, "transcript", "s1", "--json")
	var got ipc.Transcript
	if err := json.Unmarshal([]byte(out), &got); err != nil || strings.Count(out, "\n") != 1 {
		t.Fatalf("%q: %v", out, err)
	}
	if len(got.Entries) != 9 || got.Entries[0].Seq != 0 || got.Entries[8].Seq != 8 || got.End != 9 || got.Conversation != "s1-conv" {
		t.Errorf("answer = %+v", got)
	}
	if got.Entries[2].Input == "" || got.Entries[3].Text != "ok\nall good" {
		t.Errorf("a tool's input or result is missing: %+v", got.Entries[2:4])
	}
}

func TestTranscriptFollowsAsJSON(t *testing.T) {
	orig := followEvery
	followEvery = time.Millisecond
	t.Cleanup(func() { followEvery = orig })
	_, ft := transcriptDaemon(t)
	ft.follows = []func(*fakeTranscript) error{
		func(*fakeTranscript) error { return nil }, // nothing new: no line
		func(f *fakeTranscript) error {
			f.add(transcript.Entry{Kind: transcript.KindPrompt, Text: "more"})
			return nil
		},
		func(*fakeTranscript) error { return errors.New("stop") },
	}
	out, _ := acmd(t, "transcript", "s1", "--json", "--lines", "1", "--follow")
	lines := strings.Split(strings.TrimSpace(out), "\n")
	if len(lines) != 2 || !strings.Contains(lines[1], `"text":"more"`) || !strings.Contains(lines[1], `"end":10`) {
		t.Errorf("followed:\n%s", out)
	}
}

func TestTranscriptOfAHostsSession(t *testing.T) {
	_, ft := transcriptDaemon(t)
	mustRun(t, "transcript", "h1", "--lines", "1")
	if r := ft.asked[0]; r.Host != "studio" || r.ID != "h1" || r.Limit != 1 {
		t.Errorf("asked %+v", r)
	}
}

func TestTranscriptFollows(t *testing.T) {
	orig := followEvery
	followEvery = time.Millisecond
	t.Cleanup(func() { followEvery = orig })
	_, ft := transcriptDaemon(t)
	ft.follows = []func(*fakeTranscript) error{
		func(*fakeTranscript) error { return nil }, // nothing new
		func(f *fakeTranscript) error {
			f.add(transcript.Entry{Kind: transcript.KindPrompt, Text: "and the tests"})
			return nil
		},
		func(f *fakeTranscript) error { // /clear: a new conversation
			f.conversation, f.entries = "other", nil
			f.add(transcript.Entry{Kind: transcript.KindPrompt, Text: "start again"})
			return nil
		},
		func(*fakeTranscript) error { return errors.New("the daemon went away") },
	}
	out, err := acmd(t, "transcript", "s1", "--lines", "1", "--follow")
	if err == nil || !strings.Contains(err.Error(), "went away") {
		t.Fatalf("err = %v", err)
	}
	if !strings.HasSuffix(out, "\nYou: and the tests\n  — A new conversation\n\nYou: start again\n") {
		t.Errorf("followed:\n%q", out)
	}
	var afters []int
	for _, r := range ft.asked {
		if r.After != nil {
			afters = append(afters, *r.After)
		}
	}
	if len(afters) != 4 || afters[0] != 9 || afters[1] != 9 || afters[2] != 10 {
		t.Errorf("followed after %v", afters)
	}
}
