package transcript

import (
	"bufio"
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"regexp"
	"sort"
	"strings"
	"time"

	"github.com/brettmostert/agent-command/internal/core"
)

// Claude Code keeps each sub-agent's transcript beside its session's: for
// <dir>/<conversation>.jsonl, in <dir>/<conversation>/subagents/, as
// agent-<id>.jsonl, with agent-<id>.meta.json saying what it was asked
// (description), its type, the Agent call that started it (toolUseId), and
// whether it finished.

// agentID is a sub-agent's id as Claude names it: it goes into a file name.
var agentID = regexp.MustCompile(`^[A-Za-z0-9_-]{1,128}$`)

// SubagentsDir is the folder of the sub-agents of the conversation at path.
func SubagentsDir(path string) string {
	return filepath.Join(strings.TrimSuffix(path, ".jsonl"), "subagents")
}

// SubagentPath is sub-agent id's transcript, beside the conversation at path.
// An id that isn't one of Claude's is an error: it would name another file.
func SubagentPath(path, id string) (string, error) {
	if !agentID.MatchString(id) {
		return "", errors.New("that isn't a sub-agent's id")
	}
	return filepath.Join(SubagentsDir(path), "agent-"+id+".jsonl"), nil
}

type claudeMeta struct {
	AgentType     string `json:"agentType"`
	Description   string `json:"description"`
	ToolUseID     string `json:"toolUseId"`
	Finished      bool   `json:"finished"`
	StoppedByUser bool   `json:"stoppedByUser"`
}

// ClaudeSubagents are the sub-agents of the conversation at path, oldest
// first. One that hasn't finished is running. No folder is none.
func ClaudeSubagents(path string) ([]core.Subagent, error) {
	dir := SubagentsDir(path)
	names, err := filepath.Glob(filepath.Join(dir, "agent-*.jsonl"))
	if err != nil {
		return nil, err
	}
	var out []core.Subagent
	for _, name := range names {
		id := strings.TrimSuffix(strings.TrimPrefix(filepath.Base(name), "agent-"), ".jsonl")
		if !agentID.MatchString(id) {
			continue
		}
		a := core.Subagent{ID: id, Status: core.SubagentRunning, StartedAt: started(name)}
		if b, err := os.ReadFile(filepath.Join(dir, "agent-"+id+".meta.json")); err == nil { // #nosec G304 -- beside the agent's transcript
			var m claudeMeta
			if json.Unmarshal(b, &m) == nil {
				a.Description, a.Type, a.ToolID = flat(m.Description, maxSummary), flat(m.AgentType, 64), flat(m.ToolUseID, 128)
				switch {
				case m.StoppedByUser:
					a.Status = core.SubagentStopped
				case m.Finished:
					a.Status = core.SubagentDone
				}
			}
		}
		out = append(out, a)
	}
	sort.SliceStable(out, func(i, j int) bool {
		if !out[i].StartedAt.Equal(out[j].StartedAt) {
			return out[i].StartedAt.Before(out[j].StartedAt)
		}
		return out[i].ID < out[j].ID
	})
	return out, nil
}

// started is when a sub-agent's transcript starts: its first line's time,
// else the file's.
func started(path string) time.Time {
	f, err := os.Open(path) // #nosec G304 -- a sub-agent's transcript
	if err != nil {
		return time.Time{}
	}
	defer f.Close()
	r := bufio.NewReaderSize(f, 64<<10)
	line, _ := r.ReadSlice('\n')
	var l struct {
		Timestamp time.Time `json:"timestamp"`
	}
	if json.Unmarshal(line, &l) == nil && !l.Timestamp.IsZero() {
		return l.Timestamp
	}
	if info, err := f.Stat(); err == nil {
		return info.ModTime().UTC()
	}
	return time.Time{}
}

// flat is s on one line, its spaces collapsed, cut to at most n runes.
func flat(s string, n int) string {
	s = strings.Join(strings.Fields(s), " ")
	if r := []rune(s); len(r) > n {
		s = string(r[:n]) + " …"
	}
	return s
}
