package cli

import (
	"bufio"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"os"
	"os/exec"
	"time"

	"github.com/spf13/cobra"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/paths"
	"github.com/brettmostert/agent-command/internal/version"
)

// A new worktree's setup command runs in the session's own terminal, before
// its agent, so its output shows there: the host runs `acmd host setup`,
// which runs the command and then becomes the agent. If the command fails,
// the agent doesn't start: the session shows why, as an error, until you
// press Enter.

// setupArgv is argv run after setup, a new worktree's setup command, in
// session id.
func setupArgv(exe, id, setup string, argv []string) []string {
	return append([]string{exe, "host", "setup", "--session", id, "--run", setup, "--"}, argv...)
}

func newHostSetupCmd() *cobra.Command {
	var id, run string
	cmd := &cobra.Command{
		Use:    "setup --session <id> --run <command> -- <program> [args]",
		Short:  "Run a new worktree's setup command, then its agent (internal)",
		Hidden: true,
		Args:   cobra.MinimumNArgs(1),
		RunE: func(_ *cobra.Command, args []string) error {
			p, err := paths.Default()
			if err != nil {
				return err
			}
			report := func(msg string) { reportSetupFailed(p, id, msg) }
			return runSetup(os.Stdin, os.Stdout, run, args, report, execProgram)
		},
	}
	cmd.Flags().StringVar(&id, "session", "", "the acmd session")
	cmd.Flags().StringVar(&run, "run", "", "the setup command, run with sh -c")
	return cmd
}

// errSetupFailed ends `acmd host setup` after a failed setup command, which
// it has already said.
var errSetupFailed = &ExitError{Code: 1, Err: errors.New("the setup command failed")}

// runSetup runs the setup command, then start(argv). A failure is reported,
// shown, and waits for Enter.
func runSetup(in io.Reader, out io.Writer, setup string, argv []string, report func(string), start func([]string) error) error {
	fmt.Fprintf(out, "acmd: running the setup command: %s\n\n", setup)
	c := exec.Command("/bin/sh", "-c", setup) // #nosec G204 -- the user's own setup command
	c.Stdin, c.Stdout, c.Stderr = in, out, out
	if err := c.Run(); err != nil {
		why := err.Error()
		var exit *exec.ExitError
		if errors.As(err, &exit) {
			why = fmt.Sprintf("exit status %d", exit.ExitCode())
		}
		msg := fmt.Sprintf("The setup command failed (%s), so the agent didn't start.", why)
		report(msg)
		fmt.Fprintf(out, "\nacmd: %s\nPress Enter to close this session.\n", msg)
		_, _ = bufio.NewReader(in).ReadString('\n')
		return errSetupFailed
	}
	fmt.Fprintln(out)
	return start(argv)
}

// reportSetupFailed tells the daemon the setup command failed, so the
// session shows it as an error.
func reportSetupFailed(p paths.Paths, id, msg string) {
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	conn, err := ipc.Dial(ctx, p.Socket(), ipc.HelloFrom(version.Get().Version))
	var mismatch *ipc.ErrVersionMismatch
	if err != nil && !errors.As(err, &mismatch) {
		return
	}
	defer conn.Close()
	payload, _ := json.Marshal(map[string]string{"error": msg})
	_ = conn.Call(ipc.OpEvent, ipc.HookEvent{Name: string(core.EventSetupFailed), At: time.Now(), Payload: payload,
		Context: ipc.HookContext{HostSession: id}}, nil)
}
