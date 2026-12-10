package cli

import (
	"errors"
	"fmt"
	"io"
	"os/exec"
	"runtime"

	"github.com/spf13/cobra"

	"github.com/brettmostert/agent-command/internal/config"
	"github.com/brettmostert/agent-command/internal/ipc"
)

// `acmd web`: the web UI, which the daemon serves on localhost.

func newWebCmd() *cobra.Command {
	cmd := &cobra.Command{
		Use:   "web",
		Short: "Show, turn on or open the web UI: Agent Command in a browser on this machine",
		Long: "The web UI is Agent Command in a browser, served by acmd's daemon on localhost. It's off by\n" +
			"default. There's no sign-in: only programs of your own account on this machine can connect.\n" +
			"To use a host's web UI from another machine, tunnel to it: ssh -L 7434:localhost:7434 <host>.\n\n" +
			"Without a subcommand, it says whether the web UI is on, and its address.",
		Args: cobra.NoArgs,
		RunE: func(cmd *cobra.Command, _ []string) error {
			st, err := webStatus(cmd)
			if err != nil {
				return err
			}
			return printWebStatus(cmd, st)
		},
	}
	var port int
	on := &cobra.Command{
		Use:   "on",
		Short: "Turn the web UI on, on port 7434 or another one",
		Long: "Turns the web UI on, and prints its address. It stays on the port given: if another program\n" +
			"has it, the web UI doesn't start, and this fails with exit code 8.",
		Args: cobra.NoArgs,
		RunE: func(cmd *cobra.Command, _ []string) error {
			values := map[string]any{"web.enabled": true}
			if cmd.Flags().Changed("port") {
				values["web.port"] = port
			}
			st, err := setWeb(cmd, values)
			if err != nil {
				return err
			}
			if err := printWebStatus(cmd, st); err != nil {
				return err
			}
			if !st.Listening {
				return &ExitError{Code: exitPortTaken, Err: fmt.Errorf("the web UI can't start: %s", cmpOr(st.Error, "port taken"))}
			}
			return nil
		},
	}
	on.Flags().IntVar(&port, "port", config.DefaultWebPort, "the port on localhost; it's kept for next time")
	off := &cobra.Command{
		Use:   "off",
		Short: "Turn the web UI off, closing its open pages' connections",
		Args:  cobra.NoArgs,
		RunE: func(cmd *cobra.Command, _ []string) error {
			st, err := setWeb(cmd, map[string]any{"web.enabled": false})
			if err != nil {
				return err
			}
			return printWebStatus(cmd, st)
		},
	}
	open := &cobra.Command{
		Use:   "open",
		Short: "Open the web UI in your browser",
		Args:  cobra.NoArgs,
		RunE: func(cmd *cobra.Command, _ []string) error {
			st, err := webStatus(cmd)
			if err != nil {
				return err
			}
			switch {
			case !st.Enabled:
				return errors.New("the web UI is off: turn it on with acmd web on")
			case !st.Listening:
				return &ExitError{Code: exitPortTaken, Err: fmt.Errorf("the web UI can't start: %s", cmpOr(st.Error, "port taken"))}
			}
			if err := openBrowser(st.URL); err != nil {
				return fmt.Errorf("can't open a browser here (%w): go to %s", err, st.URL)
			}
			return printWebStatus(cmd, st)
		},
	}
	cmd.AddCommand(on, off, open)
	return cmd
}

func webStatus(cmd *cobra.Command) (ipc.WebStatus, error) {
	var st ipc.WebStatus
	err := remoteCall(cmd, ipc.OpWebStatus, nil, &st)
	return st, err
}

// setWeb changes the web UI's settings, and returns its state after.
func setWeb(cmd *cobra.Command, values map[string]any) (ipc.WebStatus, error) {
	if _, err := setSettings(cmd.Context(), values); err != nil {
		return ipc.WebStatus{}, err
	}
	return webStatus(cmd)
}

func printWebStatus(cmd *cobra.Command, st ipc.WebStatus) error {
	if jsonOut {
		return printJSON(jsonWriter(cmd), st)
	}
	writeWebStatus(cmd.OutOrStdout(), st)
	return nil
}

func writeWebStatus(w io.Writer, st ipc.WebStatus) {
	switch {
	case !st.Enabled:
		fmt.Fprintln(w, "Web UI: off (turn it on with: acmd web on)")
	case !st.Listening:
		fmt.Fprintf(w, "Web UI: on, but not listening: %s\n", st.Error)
	default:
		fmt.Fprintf(w, "Web UI: on, at %s\n", st.URL)
	}
}

// openBrowser opens a web address in the default browser.
var openBrowser = func(url string) error {
	name, args := browserCommand(runtime.GOOS, url)
	return exec.Command(name, args...).Run() // #nosec G204 -- the OS's own opener, with acmd's own address
}

func browserCommand(goos, url string) (string, []string) {
	switch goos {
	case "darwin":
		return "open", []string{url}
	case "windows":
		return "rundll32", []string{"url.dll,FileProtocolHandler", url}
	}
	return "xdg-open", []string{url}
}
