// Package transcript reads what an agent did in a session, from the
// transcript its harness writes: your prompts, its replies, and the tools it
// ran with what they returned. Every client shows the same entries, so the
// reading is done here, once.
package transcript

import (
	"bytes"
	"errors"
	"io"
	"os"
	"path/filepath"
	"sync"
	"time"
)

// Kinds of entry.
const (
	KindPrompt = "prompt" // what you sent: Text
	KindReply  = "reply"  // what the agent wrote: Text, as Markdown
	KindTool   = "tool"   // a tool the agent ran: Tool, ToolID, Summary, Input
	KindResult = "result" // what a tool returned: ToolID, Text, Error
	KindNote   = "note"   // something that happened, such as an interrupt: Text
)

// MaxText is the most of a text, an input or a result an entry keeps. Past
// it, the rest is cut and Cut is set.
const MaxText = 64 << 10

// Entry is one thing in a transcript. A tool's result is an entry of its own,
// after the tool, tied to it by ToolID: a transcript only grows, so an entry
// once sent never changes.
type Entry struct {
	// Seq is its place in the transcript, from 0.
	Seq  int       `json:"seq"`
	Kind string    `json:"kind"`
	Time time.Time `json:"time,omitzero"`
	Text string    `json:"text,omitempty"`
	// Tool is the tool's name, and Summary one line of what it was asked,
	// such as a command or a file.
	Tool    string `json:"tool,omitempty"`
	ToolID  string `json:"tool_id,omitempty"`
	Summary string `json:"summary,omitempty"`
	// Input is what the tool was given, as indented JSON.
	Input string `json:"input,omitempty"`
	// Error says a result is the tool failing.
	Error bool `json:"error,omitempty"`
	// Cut says Text or Input was longer than MaxText.
	Cut bool `json:"cut,omitempty"`
}

// keep is how many transcripts a Reader keeps what it read of.
const keep = 8

// Reader reads transcripts. It keeps what it read of the last few, so a
// transcript read again, as a client follows a session, costs only its new
// lines. It's safe for concurrent use.
type Reader struct {
	mu    sync.Mutex
	files map[string]*file
	order []string // least recently read first
}

// file is what a Reader read of one transcript.
type file struct {
	mu sync.Mutex
	read
}

// read is how far a file was read, and what it held.
type read struct {
	info    os.FileInfo // of the file as it was last read
	off     int64       // where the next line starts
	entries []Entry
	format  format
	agy     agyState // what an Antigravity transcript's lines so far left open
}

// format is how a transcript's lines are written.
type format int

const (
	formatClaude      format = iota
	formatClaudeAgent        // a Claude sub-agent's: only its own lines
	formatAntigravity
)

// Claude reads a Claude Code transcript: the entries of path's conversation,
// oldest first. It leaves out the lines of sub-agents. A file that doesn't
// exist yet is no entries. The slice returned is never changed: entries read
// later go after it.
func (r *Reader) Claude(path string) ([]Entry, error) {
	return r.read(path, formatClaude)
}

// ClaudeAgent reads a sub-agent's transcript, as Claude.
func (r *Reader) ClaudeAgent(path string) ([]Entry, error) {
	return r.read(path, formatClaudeAgent)
}

// Antigravity reads Antigravity's (agy's) transcript, as Claude. path is the
// one its hooks give; the fuller file beside it is read when it's there.
func (r *Reader) Antigravity(path string) ([]Entry, error) {
	return r.read(AntigravityFull(path), formatAntigravity)
}

func (r *Reader) read(path string, p format) ([]Entry, error) {
	f := r.file(filepath.Clean(path))
	f.mu.Lock()
	defer f.mu.Unlock()
	if err := f.update(path, p); err != nil {
		return nil, err
	}
	return f.entries[:len(f.entries):len(f.entries)], nil
}

// file is path's file, the most recently read now.
func (r *Reader) file(path string) *file {
	r.mu.Lock()
	defer r.mu.Unlock()
	if r.files == nil {
		r.files = map[string]*file{}
	}
	f, ok := r.files[path]
	for i, p := range r.order {
		if p == path {
			r.order = append(r.order[:i], r.order[i+1:]...)
			break
		}
	}
	if !ok {
		f = &file{}
		r.files[path] = f
	}
	r.order = append(r.order, path)
	if len(r.order) > keep {
		delete(r.files, r.order[0])
		r.order = r.order[1:]
	}
	return f
}

// update reads what was added to path since the last read. A file that was
// replaced or got shorter is read again from the start.
func (f *file) update(path string, p format) error {
	info, err := os.Stat(path)
	if errors.Is(err, os.ErrNotExist) {
		f.read = read{}
		return nil
	}
	if err != nil {
		return err
	}
	if f.info == nil || !os.SameFile(f.info, info) || info.Size() < f.off || f.format != p {
		f.read = read{format: p}
	}
	f.info = info
	if info.Size() == f.off {
		return nil
	}
	in, err := os.Open(path) // #nosec G304 -- the agent's own transcript, from its hooks
	if err != nil {
		return err
	}
	defer in.Close()
	if _, err := in.Seek(f.off, io.SeekStart); err != nil {
		return err
	}
	data, err := io.ReadAll(in)
	if err != nil {
		return err
	}
	for {
		i := bytes.IndexByte(data, '\n')
		if i < 0 {
			break // a line still being written: it's read once it ends
		}
		var es []Entry
		if f.format == formatAntigravity {
			es = f.agy.line(data[:i])
		} else {
			es = parser{sidechain: f.format == formatClaudeAgent}.line(data[:i])
		}
		for _, e := range es {
			e.Seq = len(f.entries)
			f.entries = append(f.entries, e)
		}
		data = data[i+1:]
		f.off += int64(i + 1)
	}
	return nil
}
