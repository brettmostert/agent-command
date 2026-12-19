//go:build !windows

package cli

import (
	"os"
	"os/exec"
	"syscall"
)

// setupCommand runs the user's worktree setup command under /bin/sh.
func setupCommand(setup string) *exec.Cmd {
	return exec.Command("/bin/sh", "-c", setup) // #nosec G204 -- the user's own setup command
}

// execProgram replaces this process with argv, so the agent is the
// session's process, as it is without a setup command.
func execProgram(argv []string) error {
	path, err := exec.LookPath(argv[0])
	if err != nil {
		return err
	}
	return syscall.Exec(path, argv, os.Environ()) // #nosec G204 -- the session's own harness
}
