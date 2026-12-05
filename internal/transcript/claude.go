package transcript

import (
	"bytes"
	"encoding/json"
	"slices"
	"strings"
	"time"
	"unicode/utf8"
)

// Claude Code writes its transcript as JSON lines. Most of its lines are its
// own bookkeeping; the ones read here are your messages ("user"), its
// messages ("assistant") and a compaction ("system", compact_boundary). A
// message's content is a string, or a list of blocks: text, thinking,
// tool_use, tool_result, image.

// parser turns a transcript's lines into entries. A session's transcript
// leaves out sub-agents' lines (sidechain); a sub-agent's own has only those.
type parser struct{ sidechain bool }

type claudeLine struct {
	Type             string    `json:"type"`
	Subtype          string    `json:"subtype"`
	IsMeta           bool      `json:"isMeta"`
	IsSidechain      bool      `json:"isSidechain"`
	IsCompactSummary bool      `json:"isCompactSummary"`
	Timestamp        time.Time `json:"timestamp"`
	Message          struct {
		Content json.RawMessage `json:"content"`
	} `json:"message"`
}

type claudeBlock struct {
	Type      string          `json:"type"`
	Text      string          `json:"text"`
	ID        string          `json:"id"`
	Name      string          `json:"name"`
	Input     json.RawMessage `json:"input"`
	ToolUseID string          `json:"tool_use_id"`
	Content   json.RawMessage `json:"content"`
	IsError   bool            `json:"is_error"`
	ToolName  string          `json:"tool_name"`
}

// Notes for what Claude Code records as text.
const (
	noteInterrupted = "Interrupted"
	noteCompacted   = "The conversation was compacted"
)

// line is the entries of one line.
func (p parser) line(raw []byte) []Entry {
	// Most lines are bookkeeping, some of them megabytes: skip what can't be
	// a message before decoding it.
	if !bytes.Contains(raw, []byte(`"user"`)) && !bytes.Contains(raw, []byte(`"assistant"`)) &&
		!bytes.Contains(raw, []byte(`"compact_boundary"`)) {
		return nil
	}
	var l claudeLine
	if json.Unmarshal(raw, &l) != nil || l.IsSidechain != p.sidechain {
		return nil
	}
	var out []Entry
	add := func(e Entry) {
		e.Time = l.Timestamp
		out = append(out, e)
	}
	switch l.Type {
	case "system":
		if l.Subtype == "compact_boundary" {
			add(Entry{Kind: KindNote, Text: noteCompacted})
		}
	case "user":
		if l.IsMeta || l.IsCompactSummary {
			return nil
		}
		var text string
		if json.Unmarshal(l.Message.Content, &text) == nil {
			if e, ok := userText(text); ok {
				add(e)
			}
			return out
		}
		var blocks []claudeBlock
		if json.Unmarshal(l.Message.Content, &blocks) != nil {
			return nil
		}
		var prompt []string
		for _, b := range blocks {
			switch b.Type {
			case "text":
				if strings.HasPrefix(b.Text, "[Request interrupted by user") {
					add(Entry{Kind: KindNote, Text: noteInterrupted})
				} else if t := strings.TrimSpace(b.Text); t != "" {
					prompt = append(prompt, t)
				}
			case "image":
				prompt = append(prompt, "[image]")
			case "tool_result":
				e := Entry{Kind: KindResult, ToolID: b.ToolUseID, Error: b.IsError}
				e.Text, e.Cut = cut(resultText(b.Content))
				add(e)
			}
		}
		if len(prompt) > 0 {
			e := Entry{Kind: KindPrompt}
			e.Text, e.Cut = cut(strings.Join(prompt, "\n\n"))
			add(e)
		}
	case "assistant":
		var blocks []claudeBlock
		if json.Unmarshal(l.Message.Content, &blocks) != nil {
			return nil
		}
		for _, b := range blocks {
			switch b.Type {
			case "text":
				if t := strings.TrimSpace(b.Text); t != "" && t != "(no content)" {
					e := Entry{Kind: KindReply}
					e.Text, e.Cut = cut(t)
					add(e)
				}
			case "tool_use":
				e := Entry{Kind: KindTool, Tool: b.Name, ToolID: b.ID, Summary: summary(b.Name, b.Input)}
				e.Input, e.Cut = cut(indent(b.Input))
				add(e)
			}
		}
	}
	return out
}

// userText is the entry for a message you sent as a string. Claude Code also
// records here what it did on your behalf, in tags: a slash command, a shell
// command typed with "!", and the work it woke up for.
func userText(text string) (Entry, bool) {
	t := strings.TrimSpace(text)
	switch {
	case t == "":
		return Entry{}, false
	case strings.HasPrefix(t, "[Request interrupted by user"):
		return Entry{Kind: KindNote, Text: noteInterrupted}, true
	case strings.HasPrefix(t, "<command-name>"):
		cmd := strings.TrimSpace(tag(t, "command-name") + " " + tag(t, "command-args"))
		return Entry{Kind: KindPrompt, Text: cmd}, true
	case strings.HasPrefix(t, "<bash-input>"):
		return Entry{Kind: KindPrompt, Text: "! " + tag(t, "bash-input")}, true
	case strings.HasPrefix(t, "<bash-stdout>"), strings.HasPrefix(t, "<bash-stderr>"):
		out := strings.TrimSpace(tag(t, "bash-stdout") + "\n" + tag(t, "bash-stderr"))
		if out == "" {
			return Entry{}, false
		}
		e := Entry{Kind: KindNote}
		e.Text, e.Cut = cut(out)
		return e, true
	case strings.HasPrefix(t, "<"):
		// Its own notes: a command's output, background work finishing, a
		// caveat. None of them is something you wrote.
		return Entry{}, false
	}
	e := Entry{Kind: KindPrompt}
	e.Text, e.Cut = cut(t)
	return e, true
}

// tag is the text inside <name>…</name> in s, or "".
func tag(s, name string) string {
	_, rest, ok := strings.Cut(s, "<"+name+">")
	if !ok {
		return ""
	}
	in, _, _ := strings.Cut(rest, "</"+name+">")
	return strings.TrimSpace(in)
}

// resultText is a tool result's content as text: a string, or blocks of text.
func resultText(raw json.RawMessage) string {
	var s string
	if json.Unmarshal(raw, &s) == nil {
		return s
	}
	var blocks []claudeBlock
	if json.Unmarshal(raw, &blocks) != nil {
		return ""
	}
	var parts, tools []string
	for _, b := range blocks {
		switch b.Type {
		case "text":
			parts = append(parts, b.Text)
		case "image":
			parts = append(parts, "[image]")
		case "tool_reference":
			tools = append(tools, b.ToolName)
		}
	}
	if len(tools) > 0 {
		parts = append(parts, "Loaded "+strings.Join(tools, ", "))
	}
	return strings.Join(parts, "\n")
}

// summaryKeys are the inputs that say what a tool was asked, in the order
// one is chosen for a tool with none of its own below.
var summaryKeys = []string{"description", "command", "file_path", "notebook_path", "path", "pattern", "url", "query",
	"skill", "prompt", "name"}

// summaryOf names the input that best says what each tool was asked.
var summaryOf = map[string]string{
	"Bash": "command", "Read": "file_path", "Edit": "file_path", "MultiEdit": "file_path", "Write": "file_path",
	"NotebookEdit": "notebook_path", "Grep": "pattern", "Glob": "pattern", "Agent": "description",
	"Task": "description", "WebFetch": "url", "WebSearch": "query", "Skill": "skill",
	// Antigravity's
	"run_command": "CommandLine", "read_file": "Path", "write_file": "Path", "view_file": "Path",
	"search_web": "query", "schedule": "Prompt",
}

// maxSummary is the most of a summary kept, in characters.
const maxSummary = 200

// summary is one line of what tool was asked: a command, a file, a search.
func summary(tool string, input json.RawMessage) string {
	var in map[string]any
	if json.Unmarshal(input, &in) != nil {
		return ""
	}
	keys := summaryKeys
	if k, ok := summaryOf[tool]; ok {
		keys = []string{k}
	}
	for _, k := range keys {
		if s, ok := in[k].(string); ok && strings.TrimSpace(s) != "" {
			return oneLine(s)
		}
	}
	if _, own := summaryOf[tool]; own {
		return ""
	}
	// Another tool, such as an MCP server's: its first input that's text.
	names := make([]string, 0, len(in))
	for k := range in {
		names = append(names, k)
	}
	slices.Sort(names)
	for _, k := range names {
		if s, ok := in[k].(string); ok && strings.TrimSpace(s) != "" {
			return oneLine(s)
		}
	}
	return ""
}

// oneLine is s's first line, with its spaces collapsed, cut to maxSummary.
func oneLine(s string) string {
	s = strings.TrimSpace(s)
	first, _, more := strings.Cut(s, "\n")
	s = strings.Join(strings.Fields(first), " ")
	if n := utf8.RuneCountInString(s); n > maxSummary {
		s, more = string([]rune(s)[:maxSummary]), true
	}
	if more {
		s += " …"
	}
	return s
}

// indent is input as indented JSON.
func indent(input json.RawMessage) string {
	if len(input) == 0 || string(input) == "null" {
		return ""
	}
	var b bytes.Buffer
	if json.Indent(&b, input, "", "  ") != nil {
		return string(input)
	}
	return b.String()
}

// cut is s cut to MaxText, on a character's edge, and whether it was.
func cut(s string) (string, bool) {
	if len(s) <= MaxText {
		return s, false
	}
	i := MaxText
	for i > 0 && !utf8.RuneStart(s[i]) {
		i--
	}
	return s[:i], true
}
