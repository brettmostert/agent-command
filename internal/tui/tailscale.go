package tui

import (
	"cmp"
	"fmt"
	"strings"

	tea "charm.land/bubbletea/v2"
	"github.com/charmbracelet/x/ansi"

	"github.com/brettmostert/agent-command/internal/ipc"
)

// The Tailscale screen (T): acmd's Tailscale node, where to sign in, and
// your other acmds on the tailnet, to add as hosts. It's how a machine with
// no app (Windows, a server) joins and finds its hosts.

const tailnetHelp = "↑↓/jk move · enter add as a host · o turn on/off · c copy the sign-in link · r refresh · esc back"

type peersMsg struct {
	peers []ipc.TailscalePeer
	err   error
}

func (m Model) loadPeers() tea.Cmd {
	return func() tea.Msg {
		var p []ipc.TailscalePeer
		err := m.o.Daemon.Call(ipc.OpTailscalePeers, nil, &p)
		return peersMsg{p, err}
	}
}

func (m Model) tailscale() ipc.TailscaleStatus {
	if m.snap.Tailscale == nil {
		return ipc.TailscaleStatus{State: ipc.TailscaleOff}
	}
	return *m.snap.Tailscale
}

func (m Model) openTailnet() (tea.Model, tea.Cmd) {
	m.mode, m.peerSel, m.peers, m.peersErr, m.status = modeTailnet, 0, nil, "", ""
	return m, m.loadPeers()
}

func (m Model) tailnetKey(key string) (tea.Model, tea.Cmd) {
	st := m.tailscale()
	switch key {
	case "esc", "q", "T":
		m.mode, m.status = modeList, ""
	case "up", "k":
		m.peerSel = max(m.peerSel-1, 0)
	case "down", "j":
		m.peerSel = max(min(m.peerSel+1, len(m.peers)-1), 0)
	case "r":
		return m, m.loadPeers()
	case "o":
		on := !st.Enabled
		did := "Turned Tailscale off"
		if on {
			did = "Turned Tailscale on: sign in at the link, once"
		}
		return m, m.call(ipc.OpTailscaleEnable, ipc.RemoteRef{Enabled: on}, did)
	case "c":
		if st.AuthURL == "" {
			m.status = "There's no sign-in link now."
			return m, nil
		}
		m.status = "Copied the sign-in link."
		return m, tea.SetClipboard(st.AuthURL)
	case "enter":
		if m.peerSel >= len(m.peers) {
			return m, nil
		}
		p := m.peers[m.peerSel]
		if p.Known != "" {
			m.status = p.Name + " is added already, as " + p.Known + "."
			return m, nil
		}
		return m, m.call(ipc.OpTailscaleAddPeer, ipc.TailscaleAdd{Peer: p.Name}, "Added "+p.Machine+" as a host")
	}
	return m, nil
}

// tailnetLines are the Tailscale screen's lines, and the selected one's
// index (-1: none).
func (m Model) tailnetLines(width int) ([]string, int) {
	st := m.tailscale()
	var out []string
	add := func(s string) { out = append(out, ansi.Truncate(s, width, "…")) }
	switch st.State {
	case ipc.TailscaleOff, "":
		add("  Tailscale is off. o turns it on: acmd joins your tailnet as a node of its own.")
	case ipc.TailscaleStarting:
		add("  Tailscale is starting…")
	case ipc.TailscaleError:
		add("  Tailscale can't start: " + st.Error)
	case ipc.TailscaleNeedsLogin:
		if st.AuthURL == "" {
			add("  Waiting to sign in" + cmp.Or(": "+st.Error, "…"))
			break
		}
		add("  Sign in once, as the same Tailscale account on each machine (c copies the link):")
		out = append(out, "  "+bold+st.AuthURL+reset) // whole, so it can be opened
	case ipc.TailscaleRunning:
		add(fmt.Sprintf("  On, as %s, signed in as %s", st.Name, cmp.Or(st.Login, "?")))
	}
	out = append(out, "", bold+"Your acmds on the tailnet"+reset)
	sel := -1
	switch {
	case m.peersErr != "":
		add("  " + m.peersErr)
	case st.State != ipc.TailscaleRunning:
		add("  shown once Tailscale is on and signed in")
	case len(m.peers) == 0:
		add("  none yet: turn Tailscale on on your other machines, signed in as you, and r refreshes")
	}
	for i, p := range m.peers {
		state := "offline"
		if p.Online {
			state = "online"
		}
		added := "enter adds it"
		if p.Known != "" {
			added = "added as " + p.Known
		}
		line := ansi.Truncate(fmt.Sprintf("  %-20s %-8s %s", p.Machine, state, added), width, "…")
		if i == m.peerSel {
			sel = len(out)
			line = reverse + ansi.Strip(line) + reset
		}
		out = append(out, line)
	}
	return out, sel
}

// peersText is why the peers can't be listed, in a few words.
func peersText(err error) string {
	if strings.Contains(err.Error(), "turn it on") {
		return "shown once Tailscale is on and signed in"
	}
	return "✗ " + err.Error()
}
