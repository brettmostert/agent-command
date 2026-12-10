package cli

import (
	"context"
	"fmt"
	"io"
	"strings"
	"text/tabwriter"
	"time"

	"github.com/spf13/cobra"

	"github.com/brettmostert/agent-command/internal/ipc"
)

// `acmd remote tailscale`: acmd's own Tailscale node, run by the daemon.
// It works the same on a client-only machine (Windows), whose daemon runs
// the node to reach hosts.

// tailscaleWait is how long `on` waits for the sign-in link or the tailnet.
var tailscaleWait = 2 * time.Minute

func newRemoteTailscaleCmd() *cobra.Command {
	cmd := &cobra.Command{
		Use:   "tailscale",
		Short: "Connect to your other acmds over Tailscale, with no ports to open",
		Long: "acmd can join your tailnet as a Tailscale node of its own, named acmd-<machine>. There's\n" +
			"nothing else to install. Turn it on with acmd remote tailscale on, and sign in once, in a\n" +
			"browser, at the link it prints: sign in as the same Tailscale account on each machine.\n\n" +
			"Then Hosting listens on the tailnet too, and lets in a client signed in as the same\n" +
			"Tailscale user without a request (with the act scope). On a client, acmd remote tailscale\n" +
			"peers lists your other acmds on the tailnet, and acmd remote tailscale add <peer> adds one\n" +
			"as a known host. acmd's own mutual TLS still runs inside the tailnet.\n\n" +
			"The node stays signed in until its key expires (180 days, unless you turn key expiry off\n" +
			"for it in the Tailscale admin console) or you sign it out. Its logs stay on this machine.",
		Args: cobra.NoArgs,
		RunE: func(cmd *cobra.Command, _ []string) error { return tailscaleStatus(cmd) },
	}
	status := &cobra.Command{
		Use:   "status",
		Short: "Show acmd's Tailscale node: on or off, signed in as whom, and where to sign in",
		Args:  cobra.NoArgs,
		RunE:  func(cmd *cobra.Command, _ []string) error { return tailscaleStatus(cmd) },
	}
	var noWait bool
	on := &cobra.Command{
		Use:   "on",
		Short: "Turn acmd's Tailscale node on, and print the link to sign in the first time",
		Long: "Turns the node on, and waits up to two minutes for it: it prints the link to sign in\n" +
			"at, if it needs one, and then waits for you to sign in. --no-wait returns at once.",
		Args: cobra.NoArgs,
		RunE: func(cmd *cobra.Command, _ []string) error {
			var st ipc.TailscaleStatus
			if err := remoteCall(cmd, ipc.OpTailscaleEnable, ipc.RemoteRef{Enabled: true}, &st); err != nil {
				return err
			}
			if !noWait && !jsonOut {
				st = waitForTailnet(cmd, cmd.OutOrStdout())
			}
			return showTailscale(cmd, st)
		},
	}
	on.Flags().BoolVar(&noWait, "no-wait", false, "return at once, without waiting to sign in")
	off := &cobra.Command{
		Use:   "off",
		Short: "Turn acmd's Tailscale node off. It stays signed in, for next time",
		Args:  cobra.NoArgs,
		RunE: func(cmd *cobra.Command, _ []string) error {
			var st ipc.TailscaleStatus
			if err := remoteCall(cmd, ipc.OpTailscaleEnable, ipc.RemoteRef{Enabled: false}, &st); err != nil {
				return err
			}
			return showTailscale(cmd, st)
		},
	}
	var yes bool
	logout := &cobra.Command{
		Use:   "logout",
		Short: "Sign acmd's Tailscale node out of your tailnet",
		Long: "Signs the node out. It stays on, and waits to sign in again: acmd remote tailscale status\n" +
			"prints the new link. Clients reaching this machine through the tailnet can't until then.",
		Args: cobra.NoArgs,
		RunE: func(cmd *cobra.Command, _ []string) error {
			if err := confirm(cmd.InOrStdin(), cmd.OutOrStdout(), yes, "Sign acmd's Tailscale node out of your tailnet?"); err != nil {
				return err
			}
			var st ipc.TailscaleStatus
			if err := remoteCall(cmd, ipc.OpTailscaleLogout, nil, &st); err != nil {
				return err
			}
			return showTailscale(cmd, st)
		},
	}
	logout.Flags().BoolVarP(&yes, "yes", "y", false, "don't ask first")
	peers := &cobra.Command{
		Use:   "peers",
		Short: "List your other acmds on the tailnet, and which are added here",
		Args:  cobra.NoArgs,
		RunE: func(cmd *cobra.Command, _ []string) error {
			var list []ipc.TailscalePeer
			if err := remoteCall(cmd, ipc.OpTailscalePeers, nil, &list); err != nil {
				return err
			}
			if jsonOut {
				return printJSON(jsonWriter(cmd), list)
			}
			writeTailscalePeers(cmd.OutOrStdout(), list)
			return nil
		},
	}
	var name string
	add := &cobra.Command{
		Use:   "add <peer>",
		Short: "Add one of your acmds on the tailnet as a known host",
		Long: "Adds a peer (its name from acmd remote tailscale peers, such as acmd-studio) as a known\n" +
			"host, named after its machine unless you give --name. Its fingerprint is pinned from the\n" +
			"tailnet: only machines signed in as your Tailscale user are listed. Its Hosting must be on.",
		Args: cobra.ExactArgs(1),
		RunE: func(cmd *cobra.Command, args []string) error {
			var h ipc.RemoteHost
			if err := remoteCall(cmd, ipc.OpTailscaleAddPeer, ipc.TailscaleAdd{Peer: args[0], Name: name}, &h); err != nil {
				return err
			}
			if jsonOut {
				return printJSON(jsonWriter(cmd), h)
			}
			fmt.Fprintf(cmd.OutOrStdout(), "Added %s at %s, pinned to %s.\nBrowse it with: acmd remote browse %s\n",
				h.Name, h.Address, h.Fingerprint, h.Name)
			return nil
		},
	}
	add.Flags().StringVar(&name, "name", "", "the name to know it by here (its machine's name by default)")
	cmd.AddCommand(status, on, off, logout, peers, add)
	return cmd
}

func tailscaleStatus(cmd *cobra.Command) error {
	var st ipc.TailscaleStatus
	if err := remoteCall(cmd, ipc.OpTailscale, nil, &st); err != nil {
		return err
	}
	return showTailscale(cmd, st)
}

func showTailscale(cmd *cobra.Command, st ipc.TailscaleStatus) error {
	if jsonOut {
		return printJSON(jsonWriter(cmd), st)
	}
	writeTailscaleStatus(cmd.OutOrStdout(), st)
	return nil
}

// waitForTailnet follows the node after it's turned on: it prints the
// sign-in link once there is one, and returns once the node runs, fails,
// or tailscaleWait passes.
func waitForTailnet(cmd *cobra.Command, w io.Writer) ipc.TailscaleStatus {
	ctx, cancel := context.WithTimeout(context.Background(), tailscaleWait)
	defer cancel()
	var st ipc.TailscaleStatus
	shown := ""
	for {
		if err := remoteCall(cmd, ipc.OpTailscale, nil, &st); err != nil {
			return st
		}
		switch st.State {
		case ipc.TailscaleRunning, ipc.TailscaleError, ipc.TailscaleOff:
			return st
		case ipc.TailscaleNeedsLogin:
			if st.AuthURL != "" && st.AuthURL != shown {
				shown = st.AuthURL
				fmt.Fprintf(w, "Sign in to Tailscale, as the same account on each machine:\n  %s\nWaiting for you to sign in…\n", st.AuthURL)
			}
		}
		select {
		case <-ctx.Done():
			return st
		case <-time.After(500 * time.Millisecond):
		}
	}
}

func writeTailscaleStatus(w io.Writer, st ipc.TailscaleStatus) {
	switch st.State {
	case ipc.TailscaleOff, "":
		fmt.Fprintln(w, "Tailscale:   off (turn it on with: acmd remote tailscale on)")
		return
	case ipc.TailscaleStarting:
		fmt.Fprintln(w, "Tailscale:   starting")
	case ipc.TailscaleNeedsLogin:
		if st.AuthURL != "" {
			fmt.Fprintf(w, "Tailscale:   waiting for you to sign in, at:\n  %s\n", st.AuthURL)
		} else {
			fmt.Fprintf(w, "Tailscale:   waiting to sign in%s\n", suffix(st.Error))
		}
	case ipc.TailscaleError:
		fmt.Fprintf(w, "Tailscale:   can't start: %s\n", st.Error)
		return
	case ipc.TailscaleRunning:
		fmt.Fprintf(w, "Tailscale:   on, as %s\n", st.Name)
	}
	if st.Login != "" {
		fmt.Fprintf(w, "Signed in:   %s (%s)\n", st.Login, st.Tailnet)
	}
	if st.DNSName != "" {
		fmt.Fprintf(w, "Address:     %s (%s)\n", st.DNSName, strings.Join(st.Addresses, ", "))
	}
	if !st.KeyExpiry.IsZero() {
		fmt.Fprintf(w, "Key expires: %s (turn key expiry off for it in the Tailscale admin console)\n", st.KeyExpiry.Local().Format("2 Jan 2006"))
	}
}

func suffix(s string) string {
	if s == "" {
		return ""
	}
	return ": " + s
}

func writeTailscalePeers(w io.Writer, list []ipc.TailscalePeer) {
	if len(list) == 0 {
		fmt.Fprintln(w, "No other acmd on your tailnet is signed in as you. On each machine: acmd remote tailscale on.")
		return
	}
	tw := tabwriter.NewWriter(w, 0, 0, 2, ' ', 0)
	fmt.Fprintln(tw, "PEER\tMACHINE\tADDRESS\tONLINE\tADDED AS")
	for _, p := range list {
		online := "no"
		if p.Online {
			online = "yes"
		}
		known := p.Known
		if known == "" {
			known = "- (acmd remote tailscale add " + p.Name + ")"
		}
		fmt.Fprintf(tw, "%s\t%s\t%s\t%s\t%s\n", p.Name, p.Machine, p.Address, online, known)
	}
	_ = tw.Flush()
}
