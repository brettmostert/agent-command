package transcript

import (
	"os"
	"path/filepath"
	"strings"
)

// Stored is something a harness keeps beside a session's transcript that
// helps another agent take the session over: its plans, its notes, and output
// too big for the transcript. What says what it is; Path is where it is.
type Stored struct {
	What string
	Path string
}

// StoredBeside is what the harness keeps beside the transcript at path, of
// what's there now. Claude Code keeps a project's memory in the transcript's
// folder, and a session's large tool output in a folder named for the
// session. Antigravity keeps its task list, plan and walkthrough in the
// conversation's folder, with a fuller transcript beside its own.
func StoredBeside(path string) []Stored {
	if path == "" {
		return nil
	}
	var out []Stored
	add := func(what, p string, dir bool) {
		if fi, err := os.Stat(p); err == nil && fi.IsDir() == dir {
			out = append(out, Stored{What: what, Path: p})
		}
	}
	if IsAntigravity(path) {
		brain := filepath.Dir(filepath.Dir(filepath.Dir(path)))
		add("Antigravity's task list", filepath.Join(brain, "task.md"), false)
		add("Antigravity's implementation plan", filepath.Join(brain, "implementation_plan.md"), false)
		add("Antigravity's walkthrough", filepath.Join(brain, "walkthrough.md"), false)
		if full := AntigravityFull(path); full != path {
			add("Its transcript with each tool's arguments in full", full, false)
		}
		return out
	}
	dir := filepath.Dir(path)
	add("Claude's notes on this project (its memory)", filepath.Join(dir, "memory"), true)
	conversation := strings.TrimSuffix(filepath.Base(path), filepath.Ext(path))
	add("Tool output too big for its transcript", filepath.Join(dir, conversation, "tool-results"), true)
	return out
}
