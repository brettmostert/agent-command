package cli

import (
	"errors"
	"fmt"
	"strings"

	"github.com/spf13/cobra"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/remote/api"
)

// `acmd takeover`: continue a session's work in another harness.

func newTakeOverCmd() *cobra.Command {
	var into, harness string
	cmd := &cobra.Command{
		Use:   "takeover <id> [--harness <harness> | --into <id>]",
		Short: "Continue a session's work in another harness, from its transcript",
		Long: "Takes over from a session, as when its harness runs out of usage. A new session starts in its\n" +
			"folder, beside it, in --harness (a name, or a kind for its default; by default the default\n" +
			"harness). Or --into names a session you have to take over, done with its turn or stopped.\n\n" +
			"The taker is told to read the session's transcript and what its harness and acmd kept: its\n" +
			"notes, plans, sub-agents and screen. It sums them up, and asks you before it carries on.\n" +
			"Both sessions are on one host.",
		Example: "  acmd takeover <id> --harness antigravity\n  acmd takeover <id> --into <id>",
		Args:    cobra.ExactArgs(1),
		RunE: func(cmd *cobra.Command, args []string) error {
			if into != "" && harness != "" {
				return errors.New("give --harness or --into, not both")
			}
			return withClient(cmd.Context(), func(c *client, snap snapshot) error {
				from, err := resolveSession(snap, args[0])
				if err != nil {
					return err
				}
				req := ipc.TakeOverRequest{Host: from.Host, From: from.ID}
				if into != "" {
					s, err := resolveSession(snap, into)
					if err != nil {
						return err
					}
					if s.Host != from.Host {
						return fmt.Errorf("%s and %s are on different machines: a take-over stays on one", nameOf(from), nameOf(s))
					}
					req.Into = s.ID
				} else if req.HarnessID, req.HarnessKind, err = takeOverHarness(c, snap, from.Host, harness); err != nil {
					return err
				}
				var w ipc.Session
				if err := c.call(ipc.OpSessionTakeOver, req, &w); err != nil {
					return err
				}
				s := w.Core()
				if into != "" {
					fmt.Fprintf(cmd.OutOrStdout(), "%s is taking over from %s (%s).\n", nameOf(s), nameOf(from), s.Ref())
				} else {
					fmt.Fprintf(cmd.OutOrStdout(), "Started %s to take over from %s (%s).\n", nameOf(s), nameOf(from), s.Ref())
				}
				return nil
			})
		},
	}
	cmd.Flags().StringVar(&harness, "harness", "", "the new session's harness, by name; or a kind (claude, antigravity) for its default")
	cmd.Flags().StringVar(&into, "into", "", "a session you have to take over, in place of a new one")
	return cmd
}

// takeOverHarness is what --harness names, on host ("" for this machine): a
// host's harnesses are its own.
func takeOverHarness(c *client, snap snapshot, host, sel string) (id, kind string, err error) {
	if k := strings.ToLower(strings.TrimSpace(sel)); sel == "" || k == core.HarnessTerminal || core.IsHarnessKind(k) {
		return pickHarness(nil, sel)
	}
	if host == "" {
		return pickHarness(harnessChoices(snap.Harnesses), sel)
	}
	var hs api.Harnesses
	if err := c.call(ipc.OpRemoteHarnesses, ipc.RemoteHostRef{Host: host}, &hs); err != nil {
		return "", "", err
	}
	return pickHarness(remoteHarnessChoices(hs), sel)
}
