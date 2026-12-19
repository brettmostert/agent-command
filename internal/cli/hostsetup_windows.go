//go:build windows

package cli

import (
	"errors"
	"os"
	"os/exec"
	"path/filepath"
	"strings"

	"github.com/brettmostert/agent-command/internal/setup"
)

// setupCommand runs a worktree setup command under PowerShell (pwsh.exe or
// powershell.exe) with fallback to cmd.exe.
func setupCommand(command string) *exec.Cmd {
	shell := setup.DefaultShell()
	base := strings.ToLower(filepath.Base(shell))
	if base == "cmd.exe" || base == "cmd" {
		return exec.Command(shell, "/c", command) // #nosec G204 -- the user's own setup command
	}
	return exec.Command(shell, "-NoProfile", "-Command", command) // #nosec G204 -- the user's own setup command
}

// execProgram runs argv as a child process and forwards its exit code, since
// Windows has no syscall.Exec for in-place process replacement.
func execProgram(argv []string) error {
	if len(argv) == 0 {
		return errors.New("empty command")
	}
	prog := argv[0]
	args := argv[1:]
	if ext := strings.ToLower(filepath.Ext(prog)); ext == ".cmd" || ext == ".bat" {
		comspec := os.Getenv("COMSPEC")
		if comspec == "" {
			comspec = `C:\Windows\System32\cmd.exe`
		}
		args = append([]string{"/c", prog}, args...)
		prog = comspec
	}
	c := exec.Command(prog, args...) // #nosec G204 G702 -- the session's own harness
	c.Stdin, c.Stdout, c.Stderr = os.Stdin, os.Stdout, os.Stderr
	if err := c.Run(); err != nil {
		var exit *exec.ExitError
		if errors.As(err, &exit) {
			return &ExitError{Code: exit.ExitCode(), Err: err}
		}
		return err
	}
	return nil
}
