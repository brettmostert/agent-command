package harness

import (
	"path/filepath"
	"runtime"
	"strings"
)

// Terminal runs the user's shell, with no agent.
type Terminal struct {
	Shell string // absolute path
}

// Name implements Harness.
func (Terminal) Name() string { return "terminal" }

// Command implements Harness.
func (t Terminal) Command(Spec) []string { return t.argv() }

// Resume implements Harness: a shell can't be continued, so this is a new one.
func (t Terminal) Resume(string, []string) []string { return t.argv() }

func (t Terminal) argv() []string {
	if runtime.GOOS == "windows" || isWindowsShell(t.Shell) {
		return []string{t.Shell}
	}
	return []string{t.Shell, "-l"}
}

func isWindowsShell(shell string) bool {
	base := strings.ToLower(filepath.Base(shell))
	switch base {
	case "powershell.exe", "pwsh.exe", "cmd.exe", "powershell", "cmd":
		return true
	}
	return false
}

// StatusSource implements Harness.
func (Terminal) StatusSource() StatusSource { return StatusProcess }
