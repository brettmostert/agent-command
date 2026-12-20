package daemon

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/term"
)

// fakeAgent is the OSC 7501 report every host holds.
type fakeAgent struct {
	mu sync.Mutex
	st term.AgentState
}

func (f *fakeAgent) report(state, kind, msg string) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.st = term.AgentState{State: state, Kind: kind, Msg: msg, Seq: f.st.Seq + 1, At: time.Now()}
}

func (f *fakeAgent) get(string) (term.AgentState, bool) {
	f.mu.Lock()
	defer f.mu.Unlock()
	return f.st, true
}

// agy has no hook for waiting on you; what it reports on the terminal fills
// that in: blocked is waiting with its message, working is busy, failed an
// error, done the end of the turn.
func TestAntigravityStatusFromItsReports(t *testing.T) {
	sessionsHere(t)
	p := testPaths(t)
	fh, fa := &fakeHosts{paths: p}, &fakeAgent{}
	start(t, p, func(c *Config) { c.Hosts = fh; c.FrontEvery = 20 * time.Millisecond; c.HostAgent = fa.get })
	c := dial(t, p)
	s := newSess(t, c, ipc.NewRequest{Cwd: "/w/api", HarnessKind: core.HarnessAntigravity})
	get := func() *ipc.Session { return sessionByID(t, c, s.ID) }

	fa.report("working", "", "")
	waitFor(t, "busy", func() bool { return get().Status == core.StatusBusy })

	fa.report("blocked", "permission", "Allow `npm test`?")
	waitFor(t, "waiting", func() bool { return get().Status == core.StatusWaiting })
	if got := get().StatusDetail; got != "Allow `npm test`?" {
		t.Errorf("waiting detail %q", got)
	}

	fa.report("working", "", "")
	waitFor(t, "busy again once answered", func() bool { return get().Status == core.StatusBusy })

	fa.report("failed", "", "quota exceeded")
	waitFor(t, "error", func() bool { return get().Status == core.StatusError })
	if got := get().StatusDetail; got != "quota exceeded" {
		t.Errorf("error detail %q", got)
	}

	fa.report("working", "", "")
	waitFor(t, "busy", func() bool { return get().Status == core.StatusBusy })
	fa.report("done", "", "")
	waitFor(t, "done", func() bool { return get().Status == core.StatusDone })
}

func TestAgentStateEvent(t *testing.T) {
	at := time.Now()
	for _, c := range []struct {
		st   term.AgentState
		kind core.EventKind
		text string
	}{
		{term.AgentState{State: "working"}, core.HookPreToolUse, ""},
		{term.AgentState{State: "blocked", Kind: "question", Msg: "Which one?"}, core.HookNotification, "Which one?"},
		{term.AgentState{State: "blocked", Kind: "plan"}, core.HookNotification, "plan to review"},
		{term.AgentState{State: "blocked", Kind: "auth"}, core.HookNotification, "sign in"},
		{term.AgentState{State: "blocked"}, core.HookNotification, "waiting for you"},
		{term.AgentState{State: "idle"}, core.HookStop, ""},
		{term.AgentState{State: "done"}, core.HookStop, ""},
		{term.AgentState{State: "failed"}, core.HookStopFailure, "an error"},
	} {
		c.st.At = at
		e, ok := agentStateEvent(c.st)
		if !ok || e.Kind != c.kind || e.Time != at || e.Agent != "Antigravity" {
			t.Errorf("%+v: %+v %v", c.st, e, ok)
			continue
		}
		if got := e.Message + e.Error; got != c.text {
			t.Errorf("%+v: text %q, want %q", c.st, got, c.text)
		}
	}
	if _, ok := agentStateEvent(term.AgentState{State: "sleeping"}); ok {
		t.Error("an unknown state made an event")
	}
}

// agy's done report carries the reply. Its Stop hook has usually ended the turn
// already, with no text, yet the reply still becomes the Inbox's done item.
func TestAntigravityReplyReachesTheInbox(t *testing.T) {
	sessionsHere(t)
	p := testPaths(t)
	fh, fa := &fakeHosts{paths: p}, &fakeAgent{}
	start(t, p, func(c *Config) { c.Hosts = fh; c.FrontEvery = 20 * time.Millisecond; c.HostAgent = fa.get })
	c := dial(t, p)
	s := newSess(t, c, ipc.NewRequest{Cwd: "/w/api", HarnessKind: core.HarnessAntigravity})
	in := ipc.HookContext{HostSession: s.ID}
	t0 := time.Now()
	// agy reports the prompt before each model call of the turn: it's kept once.
	for i := range 3 {
		must(t, c.Call(ipc.OpEvent, hookEvent("antigravity:PreInvocation", `{"conversationId":"c1","lastUserInput":"say\nping"}`, t0.Add(time.Duration(i)*time.Microsecond), in), nil))
	}
	must(t, c.Call(ipc.OpEvent, hookEvent("antigravity:Stop", `{"conversationId":"c1","terminationReason":"NO_TOOL_CALL"}`, t0.Add(time.Millisecond), in), nil))
	waitFor(t, "done from the hook", func() bool { return sessionByID(t, c, s.ID).Status == core.StatusDone })
	if h := inboxOf(t, c, ipc.InboxRequest{SessionID: s.ID}); len(h) != 1 || h[0].Kind != core.InboxPrompt || h[0].Text != "say\nping" {
		t.Errorf("history: %+v", h)
	}

	fa.report("done", "", "ping")
	waitFor(t, "the reply in the Inbox", func() bool {
		for _, it := range snapshot(t, c).Inbox {
			if it.SessionID == s.ID && it.Kind == core.InboxDone && it.Text == "ping" {
				return true
			}
		}
		return false
	})
}

// agy waiting on a permission makes an Inbox item with the answers its screen
// shows; picking one types its number, as agy takes it, and agy working again
// closes the item.
func TestAntigravityPermissionInTheInbox(t *testing.T) {
	sessionsHere(t)
	p := testPaths(t)
	fh, fa, typed := &fakeHosts{paths: p}, &fakeAgent{}, &sent{}
	var mu sync.Mutex
	screen, asked := "", 0
	start(t, p, func(c *Config) {
		c.Hosts, c.FrontEvery, c.HostAgent, c.SendToHost = fh, 20*time.Millisecond, fa.get, typed.send
		c.HostScreen = func(string) (string, bool) {
			mu.Lock()
			defer mu.Unlock()
			asked++
			return screen, true
		}
	})
	c := dial(t, p)
	s := newSess(t, c, ipc.NewRequest{Cwd: "/w/api", HarnessKind: core.HarnessAntigravity})
	in := ipc.HookContext{HostSession: s.ID}
	mu.Lock()
	screen = agyPermissionScreen
	mu.Unlock()
	permission := func() core.InboxItem {
		t.Helper()
		fa.report("blocked", "permission", "Approve Bash: ls -la notes2.txt")
		var item core.InboxItem
		waitFor(t, "the permission in the Inbox", func() bool {
			for _, it := range snapshot(t, c).Inbox {
				if it.SessionID == s.ID && it.Kind == core.InboxPermission {
					item = it
					return true
				}
			}
			return false
		})
		return item
	}

	// Before agy's first hook acmd doesn't know its conversation yet, but agy
	// runs there, so the answer is typed.
	item := permission()
	must(t, c.Call(ipc.OpInboxAnswer, ipc.InboxAnswer{ID: item.ID, Option: 1}, nil))
	if typed.all() != "1" {
		t.Errorf("before the first hook, typed %q", typed.all())
	}
	typed.keys = nil
	must(t, c.Call(ipc.OpEvent, hookEvent("antigravity:PreInvocation", `{"conversationId":"c1","lastUserInput":"ls"}`, time.Now(), in), nil))
	waitFor(t, "the hook closes it", func() bool { return len(snapshot(t, c).Inbox) == 0 })

	item = permission()
	if item.Text != "Approve Bash: ls -la notes2.txt" || len(item.Options) != 4 || item.Options[3] != "No, cancel" {
		t.Errorf("item: %+v", item)
	}
	time.Sleep(100 * time.Millisecond) // more ticks: a report reads the screen once
	mu.Lock()
	if asked != 2 {
		t.Errorf("screen read %d times", asked)
	}
	mu.Unlock()

	must(t, c.Call(ipc.OpInboxAnswer, ipc.InboxAnswer{ID: item.ID, Option: 1}, nil))
	if typed.all() != "1" {
		t.Errorf("typed %q", typed.all())
	}

	// Answered in agy itself instead: working closes the next item.
	fa.report("blocked", "question", "Which file?")
	waitFor(t, "the question", func() bool {
		q := snapshot(t, c).Inbox
		return len(q) == 1 && q[0].Kind == core.InboxQuestion && q[0].Text == "Which file?"
	})
	fa.report("working", "", "")
	waitFor(t, "closed once agy works", func() bool { return len(snapshot(t, c).Inbox) == 0 })

	// A sign in is answered in the session: waiting, but no item.
	fa.report("blocked", "auth", "Sign in")
	waitFor(t, "waiting", func() bool { return sessionByID(t, c, s.ID).Status == core.StatusWaiting })
	if q := snapshot(t, c).Inbox; len(q) != 0 {
		t.Errorf("sign in made an item: %+v", q)
	}
}

// agyPermissionScreen is the bottom of a real agy 1.5.10 screen at a permission
// prompt (core's tests have it with more context).
const agyPermissionScreen = `Requesting permission for:
   ls -la notes2.txt
Run this command?
> 1. Yes, run command
  2. Yes, and always allow in this conversation for commands that start with
'ls'
  3. Yes, and always allow for commands that start with 'ls' (Persist to
settings.json)
  4. No, cancel
  ↑/↓ Navigate · tab Amend · ctrl+g edit/expand command
esc to cancel                                     plan · Gemini 3.8 Flash · high
`

// A permission prompt agy reports becomes an Inbox item with the choices on its
// screen, and answering one types its number. It works before agy's first hook,
// when the session has no conversation id yet.
func TestAntigravityPermissionAnsweredFromTheInbox(t *testing.T) {
	sessionsHere(t)
	p := testPaths(t)
	typed := &sent{}
	fa := &fakeAgent{}
	start(t, p, func(c *Config) {
		c.Hosts = &fakeHosts{paths: p}
		c.SendToHost = typed.send
		c.FrontEvery = 20 * time.Millisecond
		c.HostAgent = fa.get
		c.HostScreen = func(string) (string, bool) { return agyPermissionScreen, true }
	})
	c := dial(t, p)
	s := newSess(t, c, ipc.NewRequest{Cwd: "/w/api", HarnessKind: core.HarnessAntigravity})

	fa.report("blocked", "permission", "Approve Bash: ls -la notes2.txt")
	var item core.InboxItem
	waitFor(t, "the permission in the Inbox", func() bool {
		for _, it := range snapshot(t, c).Inbox {
			if it.SessionID == s.ID && it.Kind == core.InboxPermission {
				item = it
				return true
			}
		}
		return false
	})
	if item.Text != "Approve Bash: ls -la notes2.txt" || len(item.Options) != 4 || item.Options[3] != "No, cancel" {
		t.Fatalf("item = %q %q", item.Text, item.Options)
	}
	if got := item.Options[1]; got != "Yes, and always allow in this conversation for commands that start with 'ls'" {
		t.Errorf("a wrapped option = %q", got)
	}
	if sessionByID(t, c, s.ID).ClaudeSessionID != "" {
		t.Fatal("the test needs a session without a conversation id")
	}
	must(t, c.Call(ipc.OpInboxAnswer, ipc.InboxAnswer{ID: item.ID, Option: 1}, nil))
	if typed.all() != "1" {
		t.Errorf("typed %q, want the option's number", typed.all())
	}
}

func writeAgyTranscript(t *testing.T, baseDir, convID string, lines ...string) string {
	t.Helper()
	logsDir := filepath.Join(baseDir, "brain", convID, ".system_generated", "logs")
	must(t, os.MkdirAll(logsDir, 0o700))
	p := filepath.Join(logsDir, "transcript.jsonl")
	must(t, os.WriteFile(p, []byte(strings.Join(lines, "\n")+"\n"), 0o600))
	return p
}

// agy truncates its OSC 7501 done report to a short preview (first paragraph or
// ~200 chars), so acmd reads the full Markdown reply from agy's transcript and
// deduplicates between antigravity:Stop and OSC 7501 done.
func TestAntigravityFullReplyFromTranscript(t *testing.T) {
	sessionsHere(t)
	p := testPaths(t)
	fh, fa := &fakeHosts{paths: p}, &fakeAgent{}
	start(t, p, func(c *Config) { c.Hosts = fh; c.FrontEvery = 20 * time.Millisecond; c.HostAgent = fa.get })
	c := dial(t, p)
	s := newSess(t, c, ipc.NewRequest{Cwd: "/w/api", HarnessKind: core.HarnessAntigravity})
	in := ipc.HookContext{HostSession: s.ID}
	t0 := time.Now()

	fullReply := "Both items are now shipped:\n\n### 1. First\nDetails one.\n\n### 2. Second\nDetails two."
	trPath := writeAgyTranscript(t, t.TempDir(), "conv-main",
		`{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","content":"<USER_REQUEST>\nstatus?\n</USER_REQUEST>"}`,
		`{"step_index":1,"type":"PLANNER_RESPONSE","content":`+mustJSONStr(t, fullReply)+`}`,
	)

	// Start and finish turn via hooks.
	must(t, c.Call(ipc.OpEvent, hookEvent("antigravity:PreInvocation",
		`{"conversationId":"conv-main","transcriptPath":`+mustJSONStr(t, trPath)+`,"lastUserInput":"status?"}`, t0, in), nil))
	must(t, c.Call(ipc.OpEvent, hookEvent("antigravity:Stop",
		`{"conversationId":"conv-main","transcriptPath":`+mustJSONStr(t, trPath)+`,"terminationReason":"NO_TOOL_CALL"}`, t0.Add(time.Millisecond), in), nil))

	// Then OSC 7501 done arrives with only the truncated first-line preview.
	fa.report("done", "", "Both items are now shipped:")
	time.Sleep(80 * time.Millisecond)

	items := inboxOf(t, c, ipc.InboxRequest{SessionID: s.ID})
	var doneItems []core.InboxItem
	for _, it := range items {
		if it.Kind == core.InboxDone {
			doneItems = append(doneItems, it)
		}
	}
	if len(doneItems) != 1 || doneItems[0].Text != fullReply {
		t.Fatalf("done items = %+v, want 1 item with full reply %q", doneItems, fullReply)
	}

	// Second turn: Stop fires before transcript flushes, then OSC 7501 done
	// arrives with a truncated preview after the transcript writes the full reply.
	turn2Full := "Second turn summary:\n\n- Bullet A\n- Bullet B"
	f, err := os.OpenFile(trPath, os.O_APPEND|os.O_WRONLY, 0o600)
	must(t, err)
	_, err = f.WriteString(`{"step_index":2,"source":"USER_EXPLICIT","type":"USER_INPUT","content":"<USER_REQUEST>\nnext\n</USER_REQUEST>"}` + "\n")
	must(t, err)
	must(t, f.Close())

	t1 := time.Now()
	must(t, c.Call(ipc.OpEvent, hookEvent("antigravity:PreInvocation",
		`{"conversationId":"conv-main","transcriptPath":`+mustJSONStr(t, trPath)+`,"lastUserInput":"next"}`, t1, in), nil))
	must(t, c.Call(ipc.OpEvent, hookEvent("antigravity:Stop",
		`{"conversationId":"conv-main","transcriptPath":`+mustJSONStr(t, trPath)+`,"terminationReason":"NO_TOOL_CALL"}`, t1.Add(time.Millisecond), in), nil))

	f, err = os.OpenFile(trPath, os.O_APPEND|os.O_WRONLY, 0o600)
	must(t, err)
	_, err = f.WriteString(`{"step_index":3,"type":"PLANNER_RESPONSE","content":` + mustJSONStr(t, turn2Full) + "}\n")
	must(t, err)
	must(t, f.Close())

	time.Sleep(5 * time.Millisecond)
	fa.report("done", "", "Second turn summary:…")
	waitFor(t, "second turn full reply in Inbox", func() bool {
		for _, it := range snapshot(t, c).Inbox {
			if it.SessionID == s.ID && it.Kind == core.InboxDone && it.Text == turn2Full {
				return true
			}
		}
		return false
	})
}

// Antigravity background subagents inherit ACMD_SESSION_ID and fire hooks with
// their own conversationId and SYSTEM_MESSAGE-headed transcript. They must not
// hijack the parent session's conversation or transcript path.
func TestAntigravitySubagentDoesNotHijackSession(t *testing.T) {
	sessionsHere(t)
	p := testPaths(t)
	start(t, p, func(c *Config) { c.Hosts = &fakeHosts{paths: p} })
	c := dial(t, p)
	s := newSess(t, c, ipc.NewRequest{Cwd: "/w/api", HarnessKind: core.HarnessAntigravity})
	in := ipc.HookContext{HostSession: s.ID}
	t0 := time.Now()
	base := t.TempDir()

	mainTr := writeAgyTranscript(t, base, "conv-parent",
		`{"step_index":0,"source":"USER_EXPLICIT","type":"USER_INPUT","content":"<USER_REQUEST>\nwork\n</USER_REQUEST>"}`,
	)
	subTr := writeAgyTranscript(t, base, "conv-sub",
		`{"step_index":0,"source":"SYSTEM","type":"SYSTEM_MESSAGE","content":"<SYSTEM_MESSAGE>task</SYSTEM_MESSAGE>"}`,
	)

	must(t, c.Call(ipc.OpEvent, hookEvent("antigravity:SessionStart",
		`{"conversationId":"conv-parent","transcriptPath":`+mustJSONStr(t, mainTr)+`}`, t0, in), nil))
	must(t, c.Call(ipc.OpEvent, hookEvent("antigravity:PreInvocation",
		`{"conversationId":"conv-parent","transcriptPath":`+mustJSONStr(t, mainTr)+`,"lastUserInput":"work"}`, t0.Add(time.Millisecond), in), nil))

	// Subagent fires SessionStart (even without transcript path yet), PreInvocation, and Stop mid-turn.
	must(t, c.Call(ipc.OpEvent, hookEvent("antigravity:SessionStart",
		`{"conversationId":"conv-sub"}`, t0.Add(2*time.Millisecond), in), nil))
	must(t, c.Call(ipc.OpEvent, hookEvent("antigravity:PreInvocation",
		`{"conversationId":"conv-sub","transcriptPath":`+mustJSONStr(t, subTr)+`}`, t0.Add(3*time.Millisecond), in), nil))
	must(t, c.Call(ipc.OpEvent, hookEvent("antigravity:Stop",
		`{"conversationId":"conv-sub","transcriptPath":`+mustJSONStr(t, subTr)+`,"terminationReason":"NO_TOOL_CALL"}`, t0.Add(4*time.Millisecond), in), nil))

	got := sessionByID(t, c, s.ID)
	if got.ClaudeSessionID != "conv-parent" || got.TranscriptPath != mainTr || got.Status != core.StatusBusy {
		t.Fatalf("after subagent hooks: id=%q tr=%q status=%s", got.ClaudeSessionID, got.TranscriptPath, got.Status)
	}

	// A session that was already hijacked onto a subagent transcript (e.g. before
	// this fix) self-heals back to its parent conversation on the next parent hook.
	hijacked := seedSession(t, p, &core.Session{
		Kind:            core.KindHosted,
		HarnessKind:     core.HarnessAntigravity,
		Cwd:             "/w/api",
		ClaudeSessionID: "conv-sub",
		ClaudeHistory:   []string{"conv-parent"},
		TranscriptPath:  subTr,
		Status:          core.StatusDone,
	})
	must(t, c.Call(ipc.OpEvent, hookEvent("antigravity:PreInvocation",
		`{"conversationId":"conv-parent","transcriptPath":`+mustJSONStr(t, mainTr)+`,"lastUserInput":"resume"}`,
		time.Now(), ipc.HookContext{HostSession: hijacked}), nil))
	healed := sessionByID(t, c, hijacked)
	if healed.ClaudeSessionID != "conv-parent" || healed.TranscriptPath != mainTr {
		t.Fatalf("hijacked session did not heal: id=%q tr=%q", healed.ClaudeSessionID, healed.TranscriptPath)
	}
}

func mustJSONStr(t *testing.T, s string) string {
	t.Helper()
	b, err := json.Marshal(s)
	must(t, err)
	return string(b)
}
