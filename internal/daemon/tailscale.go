package daemon

import (
	"cmp"
	"context"
	"errors"
	"fmt"
	"net"
	"path/filepath"
	"strconv"
	"strings"

	"github.com/brettmostert/agent-command/internal/config"
	"github.com/brettmostert/agent-command/internal/errcode"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/remote/tailnet"
)

// Tailscale: acmd's own node on a tailnet ([remote.tailscale]), in this
// process. Hosting listens on it too, and lets in a client of the same
// Tailscale user without a request; the client dials the hosts added from
// the tailnet through it. A client-only daemon (Windows) runs it too, to
// reach hosts.

// TailnetDir is where the node keeps its state: its keys, and that it's
// signed in.
func tailnetDir(stateDir string) string { return filepath.Join(stateDir, "tsnet") }

func (d *Daemon) startTailnet() {
	d.tailnet = tailnet.New(tailnet.Options{
		Dir: tailnetDir(d.cfg.Paths.StateDir),
		Log: d.cfg.Log,
		OnChange: func() {
			d.changes.bump()
			if d.remote != nil {
				d.remote.Reload() // Hosting listens on the tailnet, or stops
			}
		},
	})
}

// applyTailnet follows [remote.tailscale]. Starting the node can take a
// moment, so callers that mustn't wait run it in a goroutine.
func (d *Daemon) applyTailnet() {
	if d.tailnet == nil {
		return
	}
	ts := d.config().Remote.Tailscale
	d.tailnet.Apply(tailnet.Settings{Enabled: ts.Enabled, Hostname: ts.Hostname, ControlURL: ts.ControlURL})
}

func (d *Daemon) tailscaleStatus() *ipc.TailscaleStatus {
	if d.tailnet == nil {
		return nil
	}
	st := d.tailnet.Status()
	return &st
}

func isTailscaleOp(op string) bool {
	switch op {
	case ipc.OpTailscale, ipc.OpTailscaleEnable, ipc.OpTailscaleLogout, ipc.OpTailscalePeers, ipc.OpTailscaleAddPeer:
		return true
	}
	return false
}

func (d *Daemon) handleTailscale(ctx context.Context, req ipc.Request) (any, error) {
	n := d.tailnet
	switch req.Op {
	case ipc.OpTailscale:
		return n.Status(), nil
	case ipc.OpTailscaleEnable:
		ref, err := decode[ipc.RemoteRef](req.Data)
		if err != nil {
			return nil, err
		}
		if _, err := d.setConfig(ipc.ConfigSet{Values: map[string]any{"remote.tailscale.enabled": ref.Enabled}}); err != nil {
			return nil, err
		}
		go d.applyTailnet()
		st := n.Status()
		st.Enabled = ref.Enabled
		if !ref.Enabled {
			st = ipc.TailscaleStatus{State: ipc.TailscaleOff}
		} else if st.State == ipc.TailscaleOff {
			st.State = ipc.TailscaleStarting
		}
		return st, nil
	case ipc.OpTailscaleLogout:
		ctx, cancel := context.WithTimeout(ctx, d.remoteCallTimeout())
		defer cancel()
		if err := n.Logout(ctx); err != nil {
			return nil, tailnetError(err)
		}
		return n.Status(), nil
	case ipc.OpTailscalePeers:
		ctx, cancel := context.WithTimeout(ctx, d.remoteCallTimeout())
		defer cancel()
		return d.tailscalePeers(ctx)
	case ipc.OpTailscaleAddPeer:
		add, err := decode[ipc.TailscaleAdd](req.Data)
		if err != nil {
			return nil, err
		}
		ctx, cancel := context.WithTimeout(ctx, d.remoteCallTimeout())
		defer cancel()
		return d.addTailscalePeer(ctx, add)
	}
	return nil, &codedError{code: ipc.CodeUnknownOp, err: fmt.Errorf("unknown op %q", req.Op)}
}

// tailnetError is a call that needs the node on the tailnet when it isn't:
// not_running, so a client can say to turn it on.
func tailnetError(err error) error {
	if errors.Is(err, tailnet.ErrNotRunning) {
		return &codedError{code: ipc.CodeNotRunning, err: err}
	}
	return err
}

// tailscalePeers are your other acmds on the tailnet, each with the known
// host it was added as here.
func (d *Daemon) tailscalePeers(ctx context.Context) ([]ipc.TailscalePeer, error) {
	peers, err := d.tailnet.Peers(ctx)
	if err != nil {
		return nil, tailnetError(err)
	}
	known := d.client.TailnetHosts()
	for i := range peers {
		peers[i].Known = knownAs(peers[i], known)
	}
	if peers == nil {
		peers = []ipc.TailscalePeer{}
	}
	return peers, nil
}

// knownAs is the known host reached at p's name, MagicDNS name or address.
func knownAs(p ipc.TailscalePeer, known map[string]string) string {
	label, _, _ := strings.Cut(p.DNSName, ".")
	for name, addr := range known {
		host, _, err := net.SplitHostPort(addr)
		if err != nil {
			continue
		}
		for _, n := range []string{p.Name, p.DNSName, label, p.Address} {
			if n != "" && strings.EqualFold(host, n) {
				return name
			}
		}
	}
	return ""
}

// addTailscalePeer adds one of your acmds on the tailnet as a known host.
// Only nodes Tailscale says are yours are listed, so its fingerprint is
// taken from the tailnet and pinned.
func (d *Daemon) addTailscalePeer(ctx context.Context, add ipc.TailscaleAdd) (ipc.RemoteHost, error) {
	peers, err := d.tailscalePeers(ctx)
	if err != nil {
		return ipc.RemoteHost{}, err
	}
	for _, p := range peers {
		if !strings.EqualFold(p.Name, add.Peer) {
			continue
		}
		if p.Known != "" {
			return ipc.RemoteHost{}, &codedError{code: errcode.Exists, err: fmt.Errorf("%s is already a known host, %q", p.Name, p.Known)}
		}
		name := cmp.Or(strings.TrimSpace(add.Name), p.Machine)
		return d.client.AddTailnetHost(ctx, name, net.JoinHostPort(p.Name, strconv.Itoa(config.TailnetPort)))
	}
	return ipc.RemoteHost{}, &codedError{code: ipc.CodeNotFound,
		err: fmt.Errorf("there's no acmd named %q on your tailnet signed in as you: acmd remote tailscale peers lists them", add.Peer)}
}

// tailscaleHealth asks you to sign in while the node waits for it.
func tailscaleHealth(st *ipc.TailscaleStatus) *ipc.Health {
	if st == nil || !st.Enabled || st.State != ipc.TailscaleNeedsLogin {
		return nil
	}
	detail := "Agent Command's Tailscale node is waiting for you to sign in, once, so your machines can find each other."
	if st.Error != "" {
		detail = "Agent Command's Tailscale node is " + st.Error + "."
	}
	return &ipc.Health{ID: ipc.HealthTailscaleSignIn, Severity: ipc.HealthWarning, Title: "Sign in to Tailscale", Detail: detail,
		Fix: &ipc.HealthFix{Title: "Sign In…",
			Step: "Open the sign-in link in Settings → Remote → Tailscale, or from acmd remote tailscale status, and sign in as the same Tailscale account on each machine."}}
}
