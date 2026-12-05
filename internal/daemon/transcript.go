package daemon

import (
	"context"
	"path/filepath"
	"slices"
	"strings"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/transcript"
)

// transcript is a part of a session's transcript: a page from its end, an
// older page, or what came after an entry.
func (d *Daemon) transcript(ctx context.Context, r ipc.TranscriptRequest) (ipc.Transcript, error) {
	size, err := r.Size()
	if err != nil {
		return ipc.Transcript{}, badRequest("%v", err)
	}
	if r.After != nil && (*r.After < 0 || r.Cursor != "") {
		return ipc.Transcript{}, badRequest("after is an entry's seq, and goes without a cursor")
	}
	s, err := d.sessionByID(ctx, r.ID)
	if err != nil {
		return ipc.Transcript{}, err
	}
	if s.OnHost() {
		return ipc.Transcript{}, &codedError{code: ipc.CodeNotSupported,
			err: invalid("%s runs on %s: ask for it there, with its host", nameOf(s), s.Host)}
	}
	out := ipc.Transcript{ID: s.ID, Entries: []transcript.Entry{}}
	switch {
	case s.TranscriptPath != "":
	case s.IsTerminal():
		return out, &codedError{code: ipc.CodeNotSupported, err: invalid("%s is a terminal: it has no agent, so no transcript", nameOf(s))}
	default:
		return out, nil // its agent hasn't started a conversation yet
	}
	var all []transcript.Entry
	switch {
	case transcript.IsAntigravity(s.TranscriptPath):
		if r.Agent != "" {
			return ipc.Transcript{}, &codedError{code: ipc.CodeNotFound, err: invalid("%s has no sub-agent %s", nameOf(s), r.Agent)}
		}
		out.Conversation = transcript.AntigravityConversation(s.TranscriptPath)
		all, err = d.transcripts.Antigravity(s.TranscriptPath)
	case r.Agent == "":
		out.Conversation, out.Subagents = strings.TrimSuffix(filepath.Base(s.TranscriptPath), ".jsonl"), s.Subagents
		all, err = d.transcripts.Claude(s.TranscriptPath)
	default:
		if !slices.ContainsFunc(s.Subagents, func(a core.Subagent) bool { return a.ID == r.Agent }) {
			return ipc.Transcript{}, &codedError{code: ipc.CodeNotFound, err: invalid("%s has no sub-agent %s", nameOf(s), r.Agent)}
		}
		path, perr := transcript.SubagentPath(s.TranscriptPath, r.Agent)
		if perr != nil {
			return ipc.Transcript{}, badRequest("%v", perr)
		}
		out.Conversation = r.Agent
		all, err = d.transcripts.ClaudeAgent(path)
	}
	if err != nil {
		return ipc.Transcript{}, err
	}
	if all == nil {
		all = []transcript.Entry{} // [] on the wire, as for a transcript with nothing in it yet
	}
	out.End = len(all)
	if r.After != nil { // following: what came after
		from := min(*r.After, len(all))
		to := min(from+size, len(all))
		out.Entries, out.End = all[from:to], to
		return out, nil
	}
	to := len(all)
	if r.Cursor != "" {
		if to, err = r.Offset(); err != nil {
			return ipc.Transcript{}, badRequest("%v", err)
		}
		to = min(to, len(all))
	}
	from := max(0, to-size)
	out.Entries = all[from:to]
	if from > 0 {
		out.NextCursor = ipc.OffsetCursor(from)
	}
	return out, nil
}
