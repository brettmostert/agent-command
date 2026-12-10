package tui

import (
	"errors"
	"slices"
	"strings"
	"testing"

	"github.com/brettmostert/agent-command/internal/ipc"
)

func TestTheTailscaleScreenSignsInAndAddsYourAcmds(t *testing.T) {
	snap := sampleSnapshot()
	snap.Tailscale = &ipc.TailscaleStatus{Enabled: true, State: ipc.TailscaleNeedsLogin, AuthURL: "https://login.tailscale.com/a/abc"}
	h := newHarness(t, snap)
	if s := h.screen(); !strings.Contains(s, "· Tailscale: sign in (T)") {
		t.Errorf("the title doesn't ask to sign in:\n%s", s)
	}

	h.key("T")
	s := h.screen()
	for _, want := range []string{"acmd · Tailscale", "Sign in once, as the same Tailscale account on each machine",
		"https://login.tailscale.com/a/abc", "shown once Tailscale is on and signed in", "enter add as a host"} {
		if !strings.Contains(s, want) {
			t.Errorf("screen lacks %q:\n%s", want, s)
		}
	}
	h.key("c")
	if !strings.Contains(h.screen(), "Copied the sign-in link.") {
		t.Errorf("c didn't copy:\n%s", h.screen())
	}

	// Signed in: your other acmds are listed, and enter adds one.
	h.d.mu.Lock()
	h.d.snap.Tailscale = &ipc.TailscaleStatus{Enabled: true, State: ipc.TailscaleRunning, Name: "acmd-mac", Login: "you@example.com"}
	h.d.peers = []ipc.TailscalePeer{
		{Name: "acmd-mini", Machine: "mini", Online: true, Known: "mini"},
		{Name: "acmd-studio", Machine: "studio", Online: true},
	}
	h.d.mu.Unlock()
	h.send(h.m.load()())
	h.key("r")
	s = h.screen()
	for _, want := range []string{"On, as acmd-mac, signed in as you@example.com", "mini", "added as mini", "studio", "enter adds it"} {
		if !strings.Contains(s, want) {
			t.Errorf("screen lacks %q:\n%s", want, s)
		}
	}
	if sel := h.selectedLine(); !strings.Contains(sel, "mini") {
		t.Errorf("selected: %q", sel)
	}
	h.key("enter")
	if !strings.Contains(h.screen(), "mini is added already, as mini.") {
		t.Errorf("adding one added:\n%s", h.screen())
	}
	h.key("down", "down", "enter") // stays on the last
	if calls := h.d.called(); !slices.Contains(calls, ipc.OpTailscaleAddPeer+` {"peer":"acmd-studio"}`) {
		t.Errorf("calls = %v", calls)
	}
	if !strings.Contains(h.screen(), "Added studio as a host") {
		t.Errorf("after adding:\n%s", h.screen())
	}
	h.key("up", "o")
	if calls := h.d.called(); !slices.Contains(calls, ipc.OpTailscaleEnable+` {}`) {
		t.Errorf("o didn't turn it off: %v", calls)
	}
	h.key("esc")
	if s := h.screen(); !strings.Contains(s, "This machine") {
		t.Errorf("esc didn't go back:\n%s", s)
	}
}

func TestTheTailscaleScreenWhenOffOrFailing(t *testing.T) {
	h := newHarness(t, sampleSnapshot()) // a daemon with no node says nothing of it
	h.key("T")
	if s := h.screen(); !strings.Contains(s, "Tailscale is off. o turns it on") {
		t.Errorf("off:\n%s", s)
	}
	h.key("c")
	if !strings.Contains(h.screen(), "There's no sign-in link now.") {
		t.Errorf("c with no link:\n%s", h.screen())
	}
	h.key("enter") // nothing to add
	h.key("o")
	if calls := h.d.called(); !slices.Contains(calls, ipc.OpTailscaleEnable+` {"enabled":true}`) {
		t.Errorf("o didn't turn it on: %v", h.d.called())
	}
	for _, tc := range []struct {
		st   ipc.TailscaleStatus
		want string
	}{
		{ipc.TailscaleStatus{Enabled: true, State: ipc.TailscaleStarting}, "Tailscale is starting…"},
		{ipc.TailscaleStatus{Enabled: true, State: ipc.TailscaleError, Error: "no state folder"}, "Tailscale can't start: no state folder"},
		{ipc.TailscaleStatus{Enabled: true, State: ipc.TailscaleNeedsLogin, Error: "waiting for an admin"}, "Waiting to sign in: waiting for an admin"},
		{ipc.TailscaleStatus{Enabled: true, State: ipc.TailscaleRunning, Name: "acmd-mac"}, "none yet: turn Tailscale on on your other machines"},
	} {
		h.m.snap.Tailscale = &tc.st
		if s := h.screen(); !strings.Contains(s, tc.want) {
			t.Errorf("%s: screen lacks %q:\n%s", tc.st.State, tc.want, s)
		}
	}
	h.send(peersMsg{err: errors.New("the daemon went away")})
	if s := h.screen(); !strings.Contains(s, "✗ the daemon went away") {
		t.Errorf("an error listing peers:\n%s", s)
	}
	h.send(peersMsg{err: errors.New("acmd's Tailscale node isn't on the tailnet: turn it on, and sign in")})
	if s := h.screen(); !strings.Contains(s, "shown once Tailscale is on and signed in") {
		t.Errorf("not running:\n%s", s)
	}
	h.key("q")
	if h.quit || h.m.mode != modeList {
		t.Errorf("q quit the program, or stayed: quit %v, mode %v", h.quit, h.m.mode)
	}
}
