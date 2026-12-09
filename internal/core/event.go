package core

import (
	"cmp"
	"encoding/json"
	"errors"
	"fmt"
	"strings"
	"time"
	"unicode"
)

// EventKind identifies an input to the state machine: a Claude Code hook
// event name, or one of the synthetic kinds produced by acmd itself.
type EventKind string

// Hook events acmd registers.
const (
	HookSessionStart       EventKind = "SessionStart"
	HookUserPromptSubmit   EventKind = "UserPromptSubmit"
	HookPreToolUse         EventKind = "PreToolUse"
	HookPostToolUse        EventKind = "PostToolUse"
	HookPostToolUseFailure EventKind = "PostToolUseFailure"
	HookPermissionRequest  EventKind = "PermissionRequest"
	HookNotification       EventKind = "Notification"
	HookStop               EventKind = "Stop"
	HookStopFailure        EventKind = "StopFailure"
	HookSubagentStart      EventKind = "SubagentStart"
	HookSubagentStop       EventKind = "SubagentStop"
	HookPreCompact         EventKind = "PreCompact"
	HookPostCompact        EventKind = "PostCompact"
	HookCwdChanged         EventKind = "CwdChanged"
	HookSessionEnd         EventKind = "SessionEnd"
)

// Synthetic events produced by acmd.
const (
	// EventCreated: acmd started this session's host.
	EventCreated EventKind = "acmd:created"
	// EventInterrupted: the transcript shows "[Request interrupted by user".
	EventInterrupted EventKind = "acmd:interrupted"
	// EventAgentStatus: `claude agents --json` reported Event.AgentStatus.
	EventAgentStatus EventKind = "acmd:agent-status"
	// EventArchived / EventUnarchived / EventResumed: explicit user actions.
	EventArchived   EventKind = "acmd:archived"
	EventUnarchived EventKind = "acmd:unarchived"
	EventResumed    EventKind = "acmd:resumed"
	// EventFinished: the user finished the session (acmd stopped it).
	EventFinished EventKind = "acmd:finished"
	// EventForeground: a terminal's host said what runs in front (Event.Front).
	EventForeground EventKind = "acmd:foreground"
	// EventRemote: the user turned a session's Remote flag on or off. It's
	// only logged (Detail "on" or "off"): the state machine ignores it.
	EventRemote EventKind = "acmd:remote"
	// EventSetupFailed: a new worktree's setup command failed (Event.Error
	// says how), so its agent never started. The session's host sends it.
	EventSetupFailed EventKind = "acmd:setup-failed"
)

// FrontShell is Event.Front when the terminal's own shell is in front.
const FrontShell = "$shell"

// agents are the programs a terminal row shows as an agent, by name.
var agents = map[string]bool{
	"claude": true, "opencode": true, "codex": true, "gemini": true, "aider": true,
	"amp": true, "cursor-agent": true, "goose": true, "crush": true, "qwen": true,
	"agy": true,
}

// IsAgent reports whether program, a name from a terminal's host, is a coding agent.
func IsAgent(program string) bool { return agents[program] }

// AgentStatus values from `claude agents --json` "status".
// AgentStopped stands for a listed session with no pid and no status (M0 C3).
const (
	AgentBusy    = "busy"
	AgentIdle    = "idle"
	AgentWaiting = "waiting"
	AgentStopped = "stopped"
)

// Event is one input to the state machine.
type Event struct {
	Kind             EventKind
	Time             time.Time
	SessionID        string // Claude session id
	Cwd              string
	TranscriptPath   string
	Source           string // SessionStart: startup|resume|clear|compact|fork
	Reason           string // SessionEnd reason
	NotificationType string // Notification matcher, e.g. permission_prompt
	ToolName         string
	Message          string
	// Prompt is the prompt submitted, lines kept (UserPromptSubmit). It names
	// the session, and the Inbox keeps it.
	Prompt      string
	Error       string // StopFailure matcher
	AgentStatus string // EventAgentStatus only
	Front       string // EventForeground only: FrontShell or a program's name
	// LastMessage is Claude's final message of the turn (Stop), lines kept.
	LastMessage string
	// ToolInput is the tool's input (PermissionRequest, PreToolUse), as
	// JSON, capped.
	ToolInput json.RawMessage
	// BackgroundTask is the id of work a tool started in the background
	// (PostToolUse): a command, or an agent. Claude wakes up when it finishes.
	BackgroundTask string
	// Answer is what you answered AskUserQuestion with (PostToolUse): the
	// answer, or a line each for several questions. Asked is its first
	// question, which says which Inbox item it answers.
	Answer, Asked string
	// Wakeup is a UserPromptSubmit that Claude sent itself, because background
	// work finished, rather than a prompt someone typed. TaskDone is that
	// work's id ("" when it doesn't say).
	Wakeup   bool
	TaskDone string
	// Agent names the agent in messages, when it isn't Claude ("Antigravity").
	Agent string
}

// MaxHookPayload caps hook stdin.
const MaxHookPayload = 1 << 20

// ErrPayloadTooLarge is returned for hook payloads over MaxHookPayload.
var ErrPayloadTooLarge = errors.New("hook payload too large")

type hookPayload struct {
	HookEventName    string          `json:"hook_event_name"`
	SessionID        string          `json:"session_id"`
	Cwd              string          `json:"cwd"`
	TranscriptPath   string          `json:"transcript_path"`
	Source           string          `json:"source"`
	Reason           string          `json:"reason"`
	NotificationType string          `json:"notification_type"`
	ToolName         string          `json:"tool_name"`
	Message          string          `json:"message"`
	Prompt           string          `json:"prompt"`
	Error            json.RawMessage `json:"error"`
	LastMessage      string          `json:"last_assistant_message"`
	ToolInput        json.RawMessage `json:"tool_input"`
	ToolResponse     json.RawMessage `json:"tool_response"`
}

// MaxPrompt caps a prompt, in characters, as Claude's final message is.
const MaxPrompt = maxLastMessage

// Caps for the reply popup's data.
const (
	maxLastMessage = 64 << 10
	maxToolInput   = 16 << 10
)

// ParseHook turns a hook's stdin payload into an Event. name is the event
// name acmd was invoked with (`acmd hook <Event>`); it wins over the
// payload's hook_event_name when both are set. Hook stdin is untrusted
// input, so strings are sanitized and size is capped.
func ParseHook(name string, raw []byte, at time.Time) (Event, error) {
	if len(raw) > MaxHookPayload {
		return Event{}, ErrPayloadTooLarge
	}
	if event, ok := strings.CutPrefix(name, AntigravityHookPrefix); ok {
		return parseAntigravityHook(event, raw, at)
	}
	if EventKind(name) == EventSetupFailed { // from acmd itself: no agent, so no session id
		var p struct {
			Error string `json:"error"`
		}
		if err := json.Unmarshal(raw, &p); err != nil {
			return Event{}, fmt.Errorf("parse hook payload: %w", err)
		}
		return Event{Kind: EventSetupFailed, Time: at, Error: clean(p.Error, 256)}, nil
	}
	var p hookPayload
	if err := json.Unmarshal(raw, &p); err != nil {
		return Event{}, fmt.Errorf("parse hook payload: %w", err)
	}
	kind := EventKind(name)
	if kind == "" {
		kind = EventKind(p.HookEventName)
	}
	if kind == "" {
		return Event{}, errors.New("hook payload: no event name")
	}
	if p.SessionID == "" {
		return Event{}, errors.New("hook payload: no session_id")
	}
	wakeup, taskDone := finishedTask(kind, p.Prompt)
	answer, asked := questionAnswer(kind, p.ToolName, p.ToolResponse)
	return Event{
		Kind:             kind,
		Time:             at,
		SessionID:        clean(p.SessionID, 128),
		Cwd:              clean(p.Cwd, 4096),
		TranscriptPath:   clean(p.TranscriptPath, 4096),
		Source:           clean(p.Source, 64),
		Reason:           clean(p.Reason, 64),
		NotificationType: clean(p.NotificationType, 64),
		ToolName:         clean(p.ToolName, 128),
		Message:          clean(p.Message, 512),
		Prompt:           cleanText(p.Prompt, MaxPrompt),
		Error:            clean(errorString(p.Error), 128),
		LastMessage:      cleanText(p.LastMessage, maxLastMessage),
		ToolInput:        capJSON(p.ToolInput, maxToolInput),
		BackgroundTask:   backgroundTask(kind, p.ToolResponse),
		Answer:           answer,
		Asked:            asked,
		Wakeup:           wakeup,
		TaskDone:         taskDone,
	}, nil
}

// cleanText is clean for multi-line text: line breaks and tabs stay.
func cleanText(s string, limit int) string {
	var b strings.Builder
	n := 0
	for _, r := range s {
		if n == limit {
			break
		}
		if unicode.IsControl(r) && r != '\n' && r != '\t' {
			continue
		}
		b.WriteRune(r)
		n++
	}
	return strings.TrimSpace(b.String())
}

// capJSON keeps raw only when it's valid JSON within limit bytes.
func capJSON(raw json.RawMessage, limit int) json.RawMessage {
	if len(raw) == 0 || len(raw) > limit || !json.Valid(raw) {
		return nil
	}
	return append(json.RawMessage(nil), raw...)
}

// errorString accepts StopFailure's "error" as either a string or an object
// with a "type" field.
func errorString(raw json.RawMessage) string {
	if len(raw) == 0 {
		return ""
	}
	var s string
	if json.Unmarshal(raw, &s) == nil {
		return s
	}
	var o struct {
		Type string `json:"type"`
	}
	if json.Unmarshal(raw, &o) == nil {
		return o.Type
	}
	return ""
}

// clean strips control characters (including escape sequences' ESC) and
// truncates to limit runes, so values are safe for titles, notifications
// and logs.
func clean(s string, limit int) string {
	var b strings.Builder
	n := 0
	for _, r := range s {
		if n == limit {
			break
		}
		if r == '\n' || r == '\t' {
			r = ' '
		}
		if unicode.IsControl(r) {
			continue
		}
		b.WriteRune(r)
		n++
	}
	return strings.TrimSpace(b.String())
}

// taskNotice starts the prompt Claude sends itself when background work
// finishes; <task-id> inside it names the work.
const taskNotice = "<task-notification>"

// backgroundTask is the id of the work a tool started in the background, from
// its result: a command's backgroundTaskId (also set when a command ran past its
// timeout and was moved there), or an agent launched to run on its own.
func backgroundTask(kind EventKind, raw json.RawMessage) string {
	if kind != HookPostToolUse || len(raw) == 0 || len(raw) > MaxHookPayload {
		return ""
	}
	var r struct {
		BackgroundTaskID string `json:"backgroundTaskId"`
		Status           string `json:"status"`
		AgentID          string `json:"agentId"`
	}
	if json.Unmarshal(raw, &r) != nil {
		return ""
	}
	switch {
	case r.BackgroundTaskID != "":
		return clean(r.BackgroundTaskID, 128)
	case r.Status == "async_launched":
		return clean(r.AgentID, 128)
	}
	return ""
}

// maxAsked caps a question kept to find its Inbox item, in bytes.
const maxAsked = 4 << 10

// questionAnswer is what AskUserQuestion was answered with, from its result
// (PostToolUse), and its first question. One question's answer is the
// answer; several are a line each, "header: answer". Notes you added follow
// in brackets.
func questionAnswer(kind EventKind, tool string, raw json.RawMessage) (answer, asked string) {
	if kind != HookPostToolUse || tool != "AskUserQuestion" || len(raw) == 0 {
		return "", ""
	}
	var r struct {
		Questions []struct {
			Question string `json:"question"`
			Header   string `json:"header"`
		} `json:"questions"`
		Answers     map[string]string `json:"answers"`
		Annotations map[string]struct {
			Notes string `json:"notes"`
		} `json:"annotations"`
	}
	if json.Unmarshal(raw, &r) != nil || len(r.Questions) == 0 {
		return "", ""
	}
	var lines []string
	for _, q := range r.Questions {
		a := strings.TrimSpace(r.Answers[q.Question])
		if a == "" {
			continue
		}
		if n := strings.TrimSpace(r.Annotations[q.Question].Notes); n != "" {
			a += " (" + n + ")"
		}
		if len(r.Questions) > 1 {
			a = cmp.Or(strings.TrimSpace(q.Header), q.Question) + ": " + a
		}
		lines = append(lines, a)
	}
	asked = r.Questions[0].Question
	if len(lines) == 0 || asked == "" {
		return "", ""
	}
	if len(asked) > maxAsked {
		asked = strings.ToValidUTF8(asked[:maxAsked], "")
	}
	return cleanText(strings.Join(lines, "\n"), maxLastMessage), asked
}

// finishedTask reports whether a UserPromptSubmit is Claude waking up for
// finished background work, and that work's id.
func finishedTask(kind EventKind, prompt string) (bool, string) {
	p := strings.TrimSpace(prompt)
	if kind != HookUserPromptSubmit || !strings.HasPrefix(p, taskNotice) {
		return false, ""
	}
	_, rest, ok := strings.Cut(p, "<task-id>")
	if !ok {
		return true, ""
	}
	id, _, ok := strings.Cut(rest, "</task-id>")
	if !ok {
		return true, ""
	}
	return true, clean(id, 128)
}
