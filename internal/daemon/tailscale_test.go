package daemon

import (
	"errors"
	"net"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"tailscale.com/tstest/integration/testcontrol"

	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/remote/tailnet/tailnettest"
)

func TestTailscaleIsOffUntilTurnedOn(t *testing.T) {
	p := testPaths(t)
	p.ConfigDir = filepath.Join(filepath.Dir(p.StateDir), "c")
	start(t, p, func(c *Config) { c.ConfigFile = p.Config() })
	c := dial(t, p)

	var st ipc.TailscaleStatus
	if err := c.Call(ipc.OpTailscale, nil, &st); err != nil || st.State != ipc.TailscaleOff || st.Enabled {
		t.Fatalf("status = %+v, %v", st, err)
	}
	var snap ipc.Snapshot
	if err := c.Call(ipc.OpSnapshot, nil, &snap); err != nil || snap.Tailscale == nil || snap.Tailscale.State != ipc.TailscaleOff {
		t.Fatalf("snapshot's tailscale = %+v, %v", snap.Tailscale, err)
	}
	for _, call := range []struct {
		op string
		in any
	}{
		{ipc.OpTailscalePeers, nil},
		{ipc.OpTailscaleAddPeer, ipc.TailscaleAdd{Peer: "acmd-studio"}},
		{ipc.OpTailscaleLogout, nil},
	} {
		err := c.Call(call.op, call.in, nil)
		var re *ipc.RemoteError
		if !errors.As(err, &re) || re.Code != ipc.CodeNotRunning || !strings.Contains(re.Msg, "turn it on") {
			t.Errorf("%s with Tailscale off: %v", call.op, err)
		}
	}
}

// tailnetDaemon starts a daemon whose Tailscale node is acmd-name on the
// control server's tailnet, with Hosting on when hosting is set, and signs
// it in, as you would at the link it shows.
func tailnetDaemon(t *testing.T, control *testcontrol.Server, name string, hosting bool) *ipc.Conn {
	t.Helper()
	p := testPaths(t)
	p.ConfigDir = filepath.Join(filepath.Dir(p.StateDir), "c")
	set := func(section, key string, v any) {
		t.Helper()
		if err := writeSetting(p.Config(), section, key, v); err != nil {
			t.Fatal(err)
		}
	}
	set("remote.tailscale", "hostname", "acmd-"+name)
	set("remote.tailscale", "control_url", control.HTTPTestServer.URL)
	if hosting {
		ln, err := net.Listen("tcp", "127.0.0.1:0")
		if err != nil {
			t.Fatal(err)
		}
		set("remote.host", "port", ln.Addr().(*net.TCPAddr).Port)
		_ = ln.Close()
		set("remote.host", "enabled", true)
	}
	start(t, p, func(c *Config) { c.ConfigFile = p.Config() })
	c := dial(t, p)

	var st ipc.TailscaleStatus
	if err := c.Call(ipc.OpTailscaleEnable, ipc.RemoteRef{Enabled: true}, &st); err != nil || !st.Enabled {
		t.Fatalf("%s: on = %+v, %v", name, st, err)
	}
	st = waitTailscale(t, c, func(st ipc.TailscaleStatus) bool { return st.State == ipc.TailscaleNeedsLogin && st.AuthURL != "" })
	var snap ipc.Snapshot
	if err := c.Call(ipc.OpSnapshot, nil, &snap); err != nil ||
		!slices.ContainsFunc(snap.Health, func(h ipc.Health) bool { return h.ID == ipc.HealthTailscaleSignIn }) {
		t.Errorf("%s: no health item to sign in: %+v, %v", name, snap.Health, err)
	}
	if !control.CompleteAuth(st.AuthURL) {
		t.Fatalf("%s: signing in at %s failed", name, st.AuthURL)
	}
	waitTailscale(t, c, func(st ipc.TailscaleStatus) bool { return st.State == ipc.TailscaleRunning })
	return c
}

func waitTailscale(t *testing.T, c *ipc.Conn, ok func(ipc.TailscaleStatus) bool) ipc.TailscaleStatus {
	t.Helper()
	var st ipc.TailscaleStatus
	for deadline := time.Now().Add(30 * time.Second); ; time.Sleep(50 * time.Millisecond) {
		if err := c.Call(ipc.OpTailscale, nil, &st); err != nil {
			t.Fatal(err)
		}
		if ok(st) {
			return st
		}
		if time.Now().After(deadline) {
			t.Fatalf("tailscale is still %+v", st)
		}
	}
}

// eventuallyCall retries op until check passes, for what the tailnet
// reaches in its own time.
func eventuallyCall(t *testing.T, what string, try func() error) {
	t.Helper()
	var err error
	for deadline := time.Now().Add(30 * time.Second); time.Now().Before(deadline); time.Sleep(100 * time.Millisecond) {
		if err = try(); err == nil {
			return
		}
	}
	t.Fatalf("%s: %v", what, err)
}

func TestYourOtherAcmdIsFoundAddedAndLetIn(t *testing.T) {
	control := tailnettest.Control(t, true)
	studio := tailnetDaemon(t, control, "studio", true)
	laptop := tailnetDaemon(t, control, "laptop", false)

	// Hosting listens on the tailnet too.
	var hosting ipc.RemoteStatus
	eventuallyCall(t, "Hosting on the tailnet", func() error {
		if err := studio.Call(ipc.OpRemoteStatus, nil, &hosting); err != nil {
			return err
		}
		if hosting.Tailnet != "acmd-studio:7433" {
			return errors.New(hosting.Tailnet)
		}
		return nil
	})

	// The laptop finds the studio among its peers, and adds it.
	var peers []ipc.TailscalePeer
	eventuallyCall(t, "the studio among the laptop's peers", func() error {
		if err := laptop.Call(ipc.OpTailscalePeers, nil, &peers); err != nil {
			return err
		}
		if len(peers) != 1 || peers[0].Name != "acmd-studio" || peers[0].Known != "" {
			return errors.New("not yet")
		}
		return nil
	})
	// And the studio knows the laptop: its packets come from a peer it has.
	eventuallyCall(t, "the laptop among the studio's peers", func() error {
		var theirs []ipc.TailscalePeer
		if err := studio.Call(ipc.OpTailscalePeers, nil, &theirs); err != nil {
			return err
		}
		if len(theirs) != 1 || theirs[0].Name != "acmd-laptop" {
			return errors.New("not yet")
		}
		return nil
	})
	var added ipc.RemoteHost
	eventuallyCall(t, "adding the studio", func() error {
		return laptop.Call(ipc.OpTailscaleAddPeer, ipc.TailscaleAdd{Peer: "acmd-studio"}, &added)
	})
	if added.Name != "studio" || !added.Tailnet || added.Fingerprint != hosting.Fingerprint || added.Address != "acmd-studio:7433" {
		t.Errorf("added = %+v, want the studio pinned to %s", added, hosting.Fingerprint)
	}

	// The studio lets it in without a request: it's the same Tailscale user.
	eventuallyCall(t, "the laptop connected to the studio", func() error {
		var hosts []ipc.RemoteHost
		if err := laptop.Call(ipc.OpRemoteHosts, nil, &hosts); err != nil {
			return err
		}
		if len(hosts) != 1 || hosts[0].State != ipc.HostConnected {
			return errors.New("not yet: " + hosts[0].State + " " + hosts[0].Error)
		}
		return nil
	})
	var clients []ipc.RemoteClient
	if err := studio.Call(ipc.OpRemoteClients, nil, &clients); err != nil || len(clients) != 1 || clients[0].Name != "laptop" || clients[0].Scope != "act" {
		t.Errorf("the studio's clients = %+v, %v", clients, err)
	}
	var reqs []ipc.RemoteRequest
	if err := studio.Call(ipc.OpRemoteRequests, nil, &reqs); err != nil || len(reqs) != 0 {
		t.Errorf("requests = %+v, %v", reqs, err)
	}

	// Once added, the peer says so, and can't be added again.
	if err := laptop.Call(ipc.OpTailscalePeers, nil, &peers); err != nil || len(peers) != 1 || peers[0].Known != "studio" {
		t.Errorf("peers after adding = %+v, %v", peers, err)
	}
	var re *ipc.RemoteError
	if err := laptop.Call(ipc.OpTailscaleAddPeer, ipc.TailscaleAdd{Peer: "acmd-studio"}, nil); !errors.As(err, &re) || re.Code != "exists" {
		t.Errorf("adding it again: %v", err)
	}
	if err := laptop.Call(ipc.OpTailscaleAddPeer, ipc.TailscaleAdd{Peer: "acmd-nowhere"}, nil); !errors.As(err, &re) || re.Code != ipc.CodeNotFound {
		t.Errorf("adding a peer that isn't there: %v", err)
	}

	// Signing out waits to sign in again; turning it off is off.
	var st ipc.TailscaleStatus
	if err := laptop.Call(ipc.OpTailscaleLogout, nil, &st); err != nil {
		t.Fatal(err)
	}
	waitTailscale(t, laptop, func(st ipc.TailscaleStatus) bool { return st.State == ipc.TailscaleNeedsLogin })
	if err := laptop.Call(ipc.OpTailscaleEnable, ipc.RemoteRef{Enabled: false}, &st); err != nil || st.State != ipc.TailscaleOff {
		t.Fatalf("off = %+v, %v", st, err)
	}
	waitTailscale(t, laptop, func(st ipc.TailscaleStatus) bool { return st.State == ipc.TailscaleOff })
}

func TestKnownAs(t *testing.T) {
	p := ipc.TailscalePeer{Name: "acmd-studio", DNSName: "acmd-studio.tail1234.ts.net", Address: "100.64.0.2"}
	for addr, want := range map[string]string{
		"acmd-studio:7433":                 "studio",
		"ACMD-STUDIO:7433":                 "studio",
		"acmd-studio.tail1234.ts.net:7433": "studio",
		"100.64.0.2:7433":                  "studio",
		"acmd-mini:7433":                   "",
		"no port":                          "",
	} {
		if got := knownAs(p, map[string]string{"studio": addr}); got != want {
			t.Errorf("%s: %q, want %q", addr, got, want)
		}
	}
}

func TestTailscaleHealth(t *testing.T) {
	if h := tailscaleHealth(nil); h != nil {
		t.Errorf("no node: %+v", h)
	}
	if h := tailscaleHealth(&ipc.TailscaleStatus{Enabled: true, State: ipc.TailscaleRunning}); h != nil {
		t.Errorf("running: %+v", h)
	}
	h := tailscaleHealth(&ipc.TailscaleStatus{Enabled: true, State: ipc.TailscaleNeedsLogin, AuthURL: "https://login"})
	if h == nil || h.ID != ipc.HealthTailscaleSignIn || !strings.Contains(h.Detail, "sign in") {
		t.Errorf("needs login: %+v", h)
	}
	h = tailscaleHealth(&ipc.TailscaleStatus{Enabled: true, State: ipc.TailscaleNeedsLogin, Error: "signed in: waiting for an admin"})
	if h == nil || !strings.Contains(h.Detail, "waiting for an admin") {
		t.Errorf("needs an admin: %+v", h)
	}
}
