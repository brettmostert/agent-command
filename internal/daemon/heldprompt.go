package daemon

import (
	"errors"
	"io/fs"
	"os"
	"strings"

	"github.com/brettmostert/agent-command/internal/core"
)

// A new agent session's first prompt waits until its agent is ready for it. An
// agent in a folder it hasn't trusted opens on its trust dialog (agy does in
// every new worktree), and a prompt passed when it starts is lost there. So the
// session starts without it, and the daemon types it in once the agent is
// ready: Claude's first hook (SessionStart), which runs only after its trust
// dialog, or agy's idle report (OSC 7501), which comes after its trust and
// sign-in screens. Nothing is trusted for you: each dialog waits for you.
//
// The prompt is kept in a file next to the session's host socket, so a daemon
// that restarts meanwhile still sends it.

// holdsPrompt reports whether a new session of harness kind waits to be sent
// its prompt: an agent, not a terminal.
func holdsPrompt(kind string) bool {
	return kind == core.HarnessClaude || kind == core.HarnessAntigravity
}

// holdPrompt keeps session id's first prompt until its agent is ready.
func (d *Daemon) holdPrompt(id, prompt string) error {
	if err := os.MkdirAll(d.cfg.Paths.RuntimeDir, 0o700); err != nil {
		return err
	}
	return os.WriteFile(d.cfg.Paths.HeldPrompt(id), []byte(prompt), 0o600)
}

// dropPrompt forgets session id's held prompt, if it has one.
func (d *Daemon) dropPrompt(id string) {
	_ = os.Remove(d.cfg.Paths.HeldPrompt(id))
}

// holdingPrompt reports whether session id has a prompt waiting.
func (d *Daemon) holdingPrompt(id string) bool {
	_, err := os.Stat(d.cfg.Paths.HeldPrompt(id))
	return err == nil
}

// releasePrompt types session id's held prompt into its agent, once, and
// reports whether there was one. It's called without d.mu held: typing waits
// between the paste and Return.
func (d *Daemon) releasePrompt(id string) bool {
	path := d.cfg.Paths.HeldPrompt(id)
	b, err := os.ReadFile(path) // #nosec G304 -- acmd's own runtime file
	if errors.Is(err, fs.ErrNotExist) {
		return false
	}
	// Removed first: a second report of the same readiness doesn't send it again.
	if err == nil {
		err = os.Remove(path)
	}
	if err == nil {
		err = d.typeKeys(id, promptKeys(string(b)))
	}
	if err != nil {
		d.cfg.Log.Printf("session %s: the first prompt wasn't sent: %v", id, err)
	}
	return true
}

// promptKeys is what to type for prompt: a bracketed paste, so its lines stay
// one prompt, then Return.
func promptKeys(prompt string) [][]byte {
	return [][]byte{[]byte(pasteStart + stripEscapes(prompt) + pasteEnd), []byte("\r")}
}

// A bracketed paste's start and end.
const pasteStart, pasteEnd = "\x1b[200~", "\x1b[201~"

// stripEscapes leaves out ESC, so text can't end the paste early or send keys.
func stripEscapes(text string) string { return strings.ReplaceAll(text, "\x1b", "") }
