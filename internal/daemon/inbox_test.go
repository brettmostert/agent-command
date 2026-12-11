package daemon

import (
	"errors"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/errcode"
	"github.com/brettmostert/agent-command/internal/ipc"
)

// sent records what's typed into sessions.
type sent struct {
	mu   sync.Mutex
	keys []string
}

func (s *sent) send(_ string, data []byte) error {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.keys = append(s.keys, string(data))
	return nil
}

func (s *sent) all() string {
	s.mu.Lock()
	defer s.mu.Unlock()
	return strings.Join(s.keys, "|")
}

// inboxSetup starts a daemon with two hosted sessions, and sends events to them.
func inboxSetup(t *testing.T) (*ipc.Conn, *sent, *ipc.Session, *ipc.Session, func(*ipc.Session, string, string)) {
	sessionsHere(t)
	t.Helper()
	p := testPaths(t)
	typed := &sent{}
	start(t, p, func(c *Config) {
		c.Hosts = &fakeHosts{paths: p}
		c.SendToHost = typed.send
	})
	c := dial(t, p)
	a := newSess(t, c, ipc.NewRequest{Cwd: "/w/a"})
	b := newSess(t, c, ipc.NewRequest{Cwd: "/w/b"})
	return c, typed, a, b, eventSender(t, c)
}

// eventSender sends a session's hook events, each a second after the last.
func eventSender(t *testing.T, c *ipc.Conn) func(*ipc.Session, string, string) {
	at := time.Now().Add(time.Hour)
	return func(s *ipc.Session, name, payload string) {
		t.Helper()
		at = at.Add(time.Second)
		payload = `{"session_id":"` + s.ClaudeSessionID + `",` + payload + `}`
		must(t, c.Call(ipc.OpEvent, hookEvent(name, payload, at, ipc.HookContext{HostSession: s.ID}), nil))
	}
}

const (
	finished   = `"last_assistant_message":"Done."`
	permission = `"tool_name":"Bash","tool_input":{"command":"make"}`
)

// The queue holds each session's latest item, and a new one goes to the back.
func TestInboxQueueOrderAndLatestOnly(t *testing.T) {
	c, _, a, b, send := inboxSetup(t)
	send(a, "Stop", `"last_assistant_message":"First."`)
	send(b, "Stop", `"last_assistant_message":"Other."`)
	send(a, "Stop", `"last_assistant_message":"Second."`)

	q := snapshot(t, c).Inbox
	if len(q) != 2 || q[0].SessionID != b.ID || q[1].SessionID != a.ID || q[1].Text != "Second." {
		t.Fatalf("queue: %+v", q)
	}
	history := inboxOf(t, c, ipc.InboxRequest{SessionID: a.ID})
	if len(history) != 2 || history[0].Text != "Second." || history[1].Text != "First." || history[1].State != core.InboxStale {
		t.Errorf("a's history: %+v", history)
	}
	history = inboxOf(t, c, ipc.InboxRequest{})
	if len(history) != 3 {
		t.Errorf("all: %+v", history)
	}

	// Page by page, newest first: a new item meanwhile doesn't shift them.
	var page ipc.InboxPage
	must(t, c.Call(ipc.OpInbox, ipc.InboxRequest{Page: ipc.Page{Limit: 2}}, &page))
	if len(page.Items) != 2 || page.Items[0].ID != history[0].ID || page.NextCursor == "" {
		t.Fatalf("first page = %+v", page)
	}
	send(b, "Stop", `"last_assistant_message":"Newer."`)
	must(t, c.Call(ipc.OpInbox, ipc.InboxRequest{Page: ipc.Page{Limit: 2, Cursor: page.NextCursor}}, &page))
	if len(page.Items) != 1 || page.Items[0].ID != history[2].ID || page.NextCursor != "" {
		t.Errorf("last page = %+v", page)
	}
	for _, bad := range []ipc.InboxRequest{{Page: ipc.Page{Cursor: "nope"}}, {Page: ipc.Page{Limit: -1}}} {
		if err := c.Call(ipc.OpInbox, bad, nil); codeOf(err) != errcode.BadRequest {
			t.Errorf("%+v: %v", bad, err)
		}
	}
}

// Reading keeps an item in the queue; dismissing or the session moving on removes it.
func TestInboxReadDismissAndMovingOn(t *testing.T) {
	c, _, a, b, send := inboxSetup(t)
	send(a, "Stop", finished)
	send(b, "PermissionRequest", permission)
	q := snapshot(t, c).Inbox
	if q[0].Read {
		t.Fatalf("new item is read: %+v", q[0])
	}
	mutate(t, c, ipc.Mutation{Kind: ipc.MutInboxRead, Items: []ipc.ItemTarget{{ID: q[0].ID}}, Flag: true})
	if got := snapshot(t, c).Inbox; len(got) != 2 || !got[0].Read {
		t.Errorf("after read: %+v", got)
	}
	mutate(t, c, ipc.Mutation{Kind: ipc.MutInboxRead, Items: []ipc.ItemTarget{{ID: q[0].ID}}})
	if got := snapshot(t, c).Inbox; got[0].Read {
		t.Errorf("after unread: %+v", got)
	}
	mutate(t, c, ipc.Mutation{Kind: ipc.MutInboxDismiss, Items: []ipc.ItemTarget{{ID: q[0].ID}}})
	send(b, "PreToolUse", `"tool_name":"Bash"`)
	if got := snapshot(t, c).Inbox; len(got) != 0 {
		t.Errorf("queue: %+v", got)
	}
	history := inboxOf(t, c, ipc.InboxRequest{})
	if history[0].State != core.InboxStale || history[1].State != core.InboxDismissed {
		t.Errorf("history: %+v", history)
	}
	// A late dismiss doesn't change what already happened.
	mutate(t, c, ipc.Mutation{Kind: ipc.MutInboxDismiss, Items: []ipc.ItemTarget{{ID: history[0].ID}}})
	history = inboxOf(t, c, ipc.InboxRequest{})
	if history[0].State != core.InboxStale {
		t.Errorf("late dismiss: %+v", history[0])
	}
}

// Answers are typed only when the session is waiting for one.
func TestInboxAnswers(t *testing.T) {
	c, typed, a, _, send := inboxSetup(t)
	answer := func(a ipc.InboxAnswer) error { return c.Call(ipc.OpInboxAnswer, a, nil) }

	// A permission takes a number key.
	send(a, "PermissionRequest", permission)
	item := snapshot(t, c).Inbox[0]
	if err := answer(ipc.InboxAnswer{ID: item.ID, Option: 4}); err == nil {
		t.Error("answered with an option that doesn't exist")
	}
	must(t, answer(ipc.InboxAnswer{ID: item.ID, Option: 2}))
	if typed.all() != "2" {
		t.Errorf("typed %q", typed.all())
	}
	if got := snapshot(t, c).Inbox; len(got) != 0 {
		t.Errorf("queue: %+v", got)
	}
	if err := answer(ipc.InboxAnswer{ID: item.ID, Option: 1}); err == nil {
		t.Error("answered a handled item")
	}

	// While Claude is busy, nothing is typed.
	typed.keys = nil
	send(a, "Stop", finished)
	item = snapshot(t, c).Inbox[0]
	send(a, "UserPromptSubmit", `"prompt":"go"`) // stale, and busy
	if err := answer(ipc.InboxAnswer{ID: item.ID, Text: "more"}); err == nil {
		t.Error("answered while busy")
	}

	// A reply is pasted, and its Enter sent separately. An escape can't end the paste.
	send(a, "Stop", finished)
	item = snapshot(t, c).Inbox[0]
	if err := answer(ipc.InboxAnswer{ID: item.ID, Text: "  "}); err == nil {
		t.Error("sent an empty reply")
	}
	must(t, answer(ipc.InboxAnswer{ID: item.ID, Text: "more\x1b[201~"}))
	if typed.all() != "\x1b[200~more[201~\x1b[201~|\r" {
		t.Errorf("typed %q", typed.all())
	}
	history := inboxOf(t, c, ipc.InboxRequest{SessionID: a.ID})
	if history[0].State != core.InboxResponded || !history[0].Read {
		t.Errorf("after reply: %+v", history[0])
	}
}

// A question with several parts can't be answered from the inbox.
func TestInboxMultipartQuestionsGoToTheSession(t *testing.T) {
	c, typed, a, _, send := inboxSetup(t)
	send(a, "PermissionRequest", `"tool_name":"AskUserQuestion","tool_input":{"questions":[`+
		`{"question":"Color?","options":[{"label":"Red"}]},{"question":"Shape?","options":[{"label":"Round"}]}]}`)
	item := snapshot(t, c).Inbox[0]
	if !item.Multipart || len(item.Options) != 0 {
		t.Fatalf("item: %+v", item)
	}
	if err := c.Call(ipc.OpInboxAnswer, ipc.InboxAnswer{ID: item.ID, Option: 1}, nil); err == nil || typed.all() != "" {
		t.Errorf("answered: %v, typed %q", err, typed.all())
	}
}

// A question answered in the session keeps its answer, and is responded
// rather than stale. An answer to another question changes nothing.
func TestInboxKeepsAnswersGivenInTheSession(t *testing.T) {
	c, _, a, _, send := inboxSetup(t)
	ask := `"tool_name":"AskUserQuestion","tool_input":{"questions":[{"question":"Color?","options":[{"label":"Red"},{"label":"Blue"}]}]}`
	send(a, "PermissionRequest", ask)
	send(a, "PostToolUse", `"tool_name":"AskUserQuestion","tool_response":{"questions":[{"question":"Color?"}],"answers":{"Color?":"Green, please"}}`)
	h := inboxOf(t, c, ipc.InboxRequest{SessionID: a.ID})
	if len(h) != 1 || h[0].State != core.InboxResponded || h[0].Answer != "Green, please" || !h[0].Read || h[0].HandledAt.IsZero() {
		t.Errorf("answered in the session: %+v", h)
	}
	if q := snapshot(t, c).Inbox; len(q) != 0 {
		t.Errorf("queue: %+v", q)
	}

	send(a, "PermissionRequest", ask)
	send(a, "PostToolUse", `"tool_name":"AskUserQuestion","tool_response":{"questions":[{"question":"Size?"}],"answers":{"Size?":"Big"}}`)
	h = inboxOf(t, c, ipc.InboxRequest{SessionID: a.ID})
	if h[0].State != core.InboxStale || h[0].Answer != "" {
		t.Errorf("another question's answer: %+v", h[0])
	}
}

// Archiving a session closes its items, which stay in the history.
func TestInboxArchiveClosesItems(t *testing.T) {
	c, _, a, _, send := inboxSetup(t)
	send(a, "Stop", finished)
	mutate(t, c, ipc.Mutation{Kind: ipc.MutArchive, Targets: ipc.Here(a.ID)})
	if got := snapshot(t, c).Inbox; len(got) != 0 {
		t.Errorf("queue: %+v", got)
	}
	history := inboxOf(t, c, ipc.InboxRequest{SessionID: a.ID})
	if len(history) != 1 || history[0].State != core.InboxStale {
		t.Errorf("history: %+v", history)
	}
}

// A session's history is both sides: your prompts, kept with their lines, and
// what the agent sent. A prompt is never in the queue, and Claude waking itself
// isn't your prompt. Across sessions, only what the agents sent is listed.
func TestInboxKeepsYourPrompts(t *testing.T) {
	c, _, a, b, send := inboxSetup(t)
	send(a, "UserPromptSubmit", `"prompt":"fix the test\nand run it"`)
	if got := snapshot(t, c).Inbox; len(got) != 0 {
		t.Fatalf("a prompt is in the queue: %+v", got)
	}
	send(a, "Stop", finished)
	send(a, "UserPromptSubmit", `"prompt":"<task-notification><task-id>t1</task-id></task-notification>"`)
	send(a, "Stop", `"last_assistant_message":"Task done."`)
	send(b, "Stop", finished)

	h := inboxOf(t, c, ipc.InboxRequest{SessionID: a.ID})
	if len(h) != 3 || h[2].Kind != core.InboxPrompt || h[2].Text != "fix the test\nand run it" ||
		!h[2].Read || h[2].State != core.InboxResponded || h[2].HandledAt.IsZero() ||
		h[1].Kind != core.InboxDone || h[1].State != core.InboxStale || h[0].Text != "Task done." {
		t.Errorf("a's history: %+v", h)
	}
	if q := snapshot(t, c).Inbox; len(q) != 2 {
		t.Errorf("queue: %+v", q)
	}
	for _, it := range inboxOf(t, c, ipc.InboxRequest{}) {
		if it.Kind == core.InboxPrompt {
			t.Errorf("a prompt in everyone's history: %+v", it)
		}
	}
}

// An option picked in the Inbox is kept on its item, even once the session has
// moved on; a reply typed there comes back as the prompt it becomes.
func TestInboxKeepsWhatYouPicked(t *testing.T) {
	c, _, a, _, send := inboxSetup(t)
	send(a, "PermissionRequest", permission)
	item := snapshot(t, c).Inbox[0]
	must(t, c.Call(ipc.OpInboxAnswer, ipc.InboxAnswer{ID: item.ID, Option: 2}, nil))
	send(a, "PreToolUse", `"tool_name":"Bash"`)
	h := inboxOf(t, c, ipc.InboxRequest{SessionID: a.ID})
	if h[0].ID != item.ID || h[0].Answer != "Yes, and don't ask again" || h[0].State != core.InboxResponded {
		t.Errorf("after the pick: %+v", h[0])
	}

	send(a, "Stop", finished)
	item = snapshot(t, c).Inbox[0]
	must(t, c.Call(ipc.OpInboxAnswer, ipc.InboxAnswer{ID: item.ID, Text: "now the docs"}, nil))
	send(a, "UserPromptSubmit", `"prompt":"now the docs"`)
	h = inboxOf(t, c, ipc.InboxRequest{SessionID: a.ID})
	if h[0].Kind != core.InboxPrompt || h[0].Text != "now the docs" || h[1].Answer != "" {
		t.Errorf("after the reply: %+v", h[:2])
	}
}

// A pick that can't be typed isn't kept.
func TestInboxPickThatFailsIsNotKept(t *testing.T) {
	sessionsHere(t)
	p := testPaths(t)
	start(t, p, func(c *Config) {
		c.Hosts = &fakeHosts{paths: p}
		c.SendToHost = func(string, []byte) error { return errors.New("gone") }
	})
	c := dial(t, p)
	a := newSess(t, c, ipc.NewRequest{Cwd: "/w/a"})
	payload := `{"session_id":"` + a.ClaudeSessionID + `",` + permission + `}`
	must(t, c.Call(ipc.OpEvent, hookEvent("PermissionRequest", payload, time.Now(), ipc.HookContext{HostSession: a.ID}), nil))
	item := snapshot(t, c).Inbox[0]
	if err := c.Call(ipc.OpInboxAnswer, ipc.InboxAnswer{ID: item.ID, Option: 1}, nil); err == nil {
		t.Fatal("answered a session that can't be reached")
	}
	if got := snapshot(t, c).Inbox[0]; got.Answer != "" || got.State != core.InboxOpen {
		t.Errorf("item: %+v", got)
	}
}
