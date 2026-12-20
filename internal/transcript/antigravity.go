package transcript

import (
	"bufio"
	"encoding/json"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"strings"
	"time"
)

// Antigravity's CLI (agy) writes each conversation's transcript as JSON lines,
// one step each, at <appData>/brain/<conversation>/.system_generated/logs/:
// transcript.jsonl, which its hooks name, and transcript_full.jsonl beside it,
// the same with each tool's arguments as JSON rather than text. A step is your
// prompt (USER_INPUT), the model's turn (PLANNER_RESPONSE: its reply, its
// thinking and the tools it calls), a tool's result (GENERIC), or what agy
// tells the model (SYSTEM_MESSAGE). Its format isn't documented: a line that
// can't be read is a note, not an error.

// IsAntigravity reports whether path is an Antigravity transcript, as its
// hooks name it, rather than Claude's.
func IsAntigravity(path string) bool {
	dir := filepath.Dir(path)
	return strings.HasPrefix(filepath.Base(path), "transcript") && filepath.Base(dir) == "logs" &&
		filepath.Base(filepath.Dir(dir)) == ".system_generated"
}

// AntigravityConversation is the conversation an Antigravity transcript is of.
func AntigravityConversation(path string) string {
	return filepath.Base(filepath.Dir(filepath.Dir(filepath.Dir(path))))
}

// AntigravityFull is the fuller transcript beside path, when it's there.
func AntigravityFull(path string) string {
	full := filepath.Join(filepath.Dir(path), "transcript_full.jsonl")
	if _, err := os.Stat(full); err == nil {
		return full
	}
	return path
}

// IsAntigravitySubagent reports whether path belongs to an Antigravity subagent
// rather than the user's top-level conversation. Subagent transcripts start
// with a SYSTEM / SYSTEM_MESSAGE step instead of USER_INPUT.
func IsAntigravitySubagent(path string) bool {
	if !IsAntigravity(path) {
		return false
	}
	f, err := os.Open(AntigravityFull(path)) // #nosec G304 -- the agent's own transcript, from its hooks
	if err != nil {
		return false
	}
	defer f.Close()
	r := bufio.NewReaderSize(io.LimitReader(f, 64<<10), 8<<10)
	for {
		line, err := r.ReadString('\n')
		trimmed := strings.TrimSpace(line)
		if trimmed != "" {
			var head struct {
				Source string `json:"source"`
				Type   string `json:"type"`
			}
			if json.Unmarshal([]byte(trimmed), &head) != nil {
				return false
			}
			return head.Type == "SYSTEM_MESSAGE" || head.Source == "SYSTEM"
		}
		if err != nil {
			return false
		}
	}
}

// LastAntigravityReply returns the newest non-empty assistant reply from the
// current turn of an Antigravity transcript (stopping at the most recent user
// prompt so an earlier turn's reply is never returned).
func (r *Reader) LastAntigravityReply(path string) (string, bool) {
	if !IsAntigravity(path) {
		return "", false
	}
	entries, err := r.Antigravity(path)
	if err != nil {
		return "", false
	}
	for i := len(entries) - 1; i >= 0; i-- {
		switch entries[i].Kind {
		case KindPrompt:
			return "", false
		case KindReply:
			if t := strings.TrimSpace(entries[i].Text); t != "" {
				return t, true
			}
		}
	}
	return "", false
}

// noteSkipped stands for a line that couldn't be read.
const noteSkipped = "A step acmd couldn't read was skipped"

type agyLine struct {
	Step      int       `json:"step_index"`
	Type      string    `json:"type"`
	Status    string    `json:"status"`
	CreatedAt time.Time `json:"created_at"`
	Content   string    `json:"content"`
	Error     string    `json:"error"`
	ToolCalls []struct {
		Name string          `json:"name"`
		Args json.RawMessage `json:"args"`
	} `json:"tool_calls"`
}

// agyState is what earlier lines left open: agy's tool calls have no ids, so
// each result is the oldest call still waiting for one.
type agyState struct {
	waiting []string
}

func (s *agyState) line(raw []byte) []Entry {
	var l agyLine
	if json.Unmarshal(raw, &l) != nil {
		return []Entry{{Kind: KindNote, Text: noteSkipped}}
	}
	var out []Entry
	add := func(e Entry) {
		e.Time = l.CreatedAt
		out = append(out, e)
	}
	switch l.Type {
	case "USER_INPUT":
		e := Entry{Kind: KindPrompt}
		e.Text, e.Cut = cut(userRequest(l.Content))
		add(e)
	case "PLANNER_RESPONSE":
		if t := strings.TrimSpace(l.Content); t != "" {
			e := Entry{Kind: KindReply}
			e.Text, e.Cut = cut(t)
			add(e)
		}
		for i, c := range l.ToolCalls {
			args := c.Args
			var text string
			if json.Unmarshal(args, &text) == nil { // transcript.jsonl has them as text
				args = json.RawMessage(text)
			}
			id := fmt.Sprintf("agy-%d-%d", l.Step, i)
			e := Entry{Kind: KindTool, Tool: c.Name, ToolID: id, Summary: summary(c.Name, args)}
			e.Input, e.Cut = cut(indent(args))
			add(e)
			s.waiting = append(s.waiting, id)
		}
	case "GENERIC":
		if len(s.waiting) == 0 {
			return nil // a step that answers no tool
		}
		e := Entry{Kind: KindResult, ToolID: s.waiting[0], Error: l.Status == "ERROR" || l.Status == "INVALID" || l.Error != ""}
		s.waiting = s.waiting[1:]
		text := resultBody(l.Content)
		if text == "" {
			text = strings.TrimSpace(l.Error)
		}
		e.Text, e.Cut = cut(text)
		add(e)
	}
	return out // a SYSTEM_MESSAGE, or a type from a newer agy, isn't shown
}

// userRequest is what you typed, from a prompt step: agy wraps it in
// <USER_REQUEST> and adds what it knows about your editor.
func userRequest(s string) string {
	if _, rest, ok := strings.Cut(s, "<USER_REQUEST>"); ok {
		s, _, _ = strings.Cut(rest, "</USER_REQUEST>")
	}
	return strings.TrimSpace(s)
}

// resultBody is a tool's result without the times agy puts first.
func resultBody(s string) string {
	lines := strings.Split(s, "\n")
	for len(lines) > 0 && (strings.HasPrefix(lines[0], "Created At: ") || strings.HasPrefix(lines[0], "Completed At: ")) {
		lines = lines[1:]
	}
	return strings.TrimSpace(strings.Join(lines, "\n"))
}
