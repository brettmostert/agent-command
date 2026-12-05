package daemon

import (
	"slices"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/transcript"
)

// refreshSubagents reads s's sub-agents again from beside its transcript,
// after a hook that may have changed them, and reports whether they changed.
// Once its agent has ended, none of them is running.
func refreshSubagents(s *core.Session, e core.Event) bool {
	switch e.Kind {
	case core.HookSessionStart, core.HookSessionEnd, core.HookSubagentStart, core.HookSubagentStop,
		core.HookStop, core.HookUserPromptSubmit:
	default:
		return false
	}
	var subs []core.Subagent
	if s.TranscriptPath != "" && !transcript.IsAntigravity(s.TranscriptPath) {
		var err error
		if subs, err = transcript.ClaudeSubagents(s.TranscriptPath); err != nil {
			return false // the folder can't be read now: keep what it had
		}
	}
	if e.Kind == core.HookSessionEnd {
		for i := range subs {
			if subs[i].Status == core.SubagentRunning {
				subs[i].Status = core.SubagentStopped
			}
		}
	}
	if slices.EqualFunc(subs, s.Subagents, sameSubagent) {
		return false
	}
	s.Subagents = subs
	return true
}

// sameSubagent compares times as instants: one read back from the store has
// lost its clock reading.
func sameSubagent(a, b core.Subagent) bool {
	ta, tb := a.StartedAt, b.StartedAt
	a.StartedAt, b.StartedAt = ta.UTC(), ta.UTC()
	return a == b && ta.Equal(tb)
}
