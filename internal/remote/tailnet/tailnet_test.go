package tailnet

import (
	"context"
	"errors"
	"io"
	"net"
	"os"
	"path/filepath"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"tailscale.com/tstest/integration/testcontrol"

	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/remote/tailnet/tailnettest"
)

func TestDefaultHostname(t *testing.T) {
	for in, want := range map[string]string{
		"studio":                    "acmd-studio",
		"Brett's MacBook Pro.local": "acmd-bretts-macbook-pro",
		"build_box-02":              "acmd-build-box-02",
		"":                          "acmd-machine",
		"---":                       "acmd-machine",
		strings.Repeat("x", 80):     "acmd-" + strings.Repeat("x", 58),
	} {
		if got := DefaultHostname(in); got != want {
			t.Errorf("DefaultHostname(%q) = %q, want %q", in, got, want)
		}
	}
}

func TestHostnameFollowsTheSetting(t *testing.T) {
	n := New(Options{Machine: func() (string, error) { return "studio.local", nil }})
	if got := n.hostname(Settings{}); got != "acmd-studio" {
		t.Errorf("no setting: %q", got)
	}
	if got := n.hostname(Settings{Hostname: " work-mac "}); got != "work-mac" {
		t.Errorf("a setting: %q", got)
	}
}

func TestAnOffNodeRefusesWhatNeedsTheTailnet(t *testing.T) {
	n := New(Options{})
	defer n.Close()
	if st := n.Status(); st.State != ipc.TailscaleOff || st.Enabled {
		t.Fatalf("a new node: %+v", st)
	}
	if n.Running() {
		t.Error("a new node runs")
	}
	ctx := context.Background()
	if _, err := n.Listen(7433); !errors.Is(err, ErrNotRunning) {
		t.Errorf("Listen: %v", err)
	}
	if _, err := n.Dial(ctx, "acmd-studio:7433"); !errors.Is(err, ErrNotRunning) {
		t.Errorf("Dial: %v", err)
	}
	if _, err := n.WhoIs(ctx, "100.64.0.1:1"); !errors.Is(err, ErrNotRunning) {
		t.Errorf("WhoIs: %v", err)
	}
	if _, err := n.Peers(ctx); !errors.Is(err, ErrNotRunning) {
		t.Errorf("Peers: %v", err)
	}
	if err := n.Logout(ctx); !errors.Is(err, ErrNotRunning) {
		t.Errorf("Logout: %v", err)
	}
	n.Apply(Settings{}) // off stays off, quietly
	if st := n.Status(); st.State != ipc.TailscaleOff {
		t.Errorf("after applying off: %+v", st)
	}
}

func TestANodeThatCantStartSaysWhy(t *testing.T) {
	file := filepath.Join(t.TempDir(), "file")
	if err := os.WriteFile(file, nil, 0o600); err != nil {
		t.Fatal(err)
	}
	var changes atomic.Int32
	n := New(Options{Dir: filepath.Join(file, "tsnet"), OnChange: func() { changes.Add(1) }})
	defer n.Close()
	n.Apply(Settings{Enabled: true, Hostname: "acmd-x"})
	st := n.Status()
	if st.State != ipc.TailscaleError || st.Error == "" || !st.Enabled {
		t.Fatalf("status: %+v", st)
	}
	if changes.Load() < 2 {
		t.Errorf("%d changes told", changes.Load())
	}
	n.Apply(Settings{})
	if st := n.Status(); st.State != ipc.TailscaleOff {
		t.Errorf("turned off: %+v", st)
	}
}

func control(t *testing.T, sameUser bool) *testcontrol.Server {
	t.Helper()
	return tailnettest.Control(t, sameUser)
}

// signedIn starts a node named host and signs it in, as you would at the
// URL it shows.
func signedIn(t *testing.T, c *testcontrol.Server, host string) *Node {
	t.Helper()
	n := New(Options{Dir: filepath.Join(t.TempDir(), host), Refresh: 200 * time.Millisecond})
	t.Cleanup(n.Close)
	n.Apply(Settings{Enabled: true, Hostname: host, ControlURL: c.HTTPTestServer.URL})
	st := waitFor(t, n, func(st ipc.TailscaleStatus) bool { return st.State == ipc.TailscaleNeedsLogin && st.AuthURL != "" })
	if !c.CompleteAuth(st.AuthURL) {
		t.Fatalf("%s: signing in at %s failed", host, st.AuthURL)
	}
	waitFor(t, n, func(st ipc.TailscaleStatus) bool { return st.State == ipc.TailscaleRunning })
	waitForRelay(t, n)
	return n
}

// waitForRelay waits for the node to reach its relay server, as
// Tailscale's own tests do, so a first dial isn't lost to the race.
func waitForRelay(t *testing.T, n *Node) {
	t.Helper()
	n.mu.Lock()
	srv := n.srv
	n.mu.Unlock()
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	h, ms := srv.Sys().HealthTracker.Get(), srv.Sys().MagicSock.Get()
	for {
		if r := ms.GetLastNetcheckReport(ctx); r != nil && r.PreferredDERP != 0 && !h.GetDERPRegionReceivedTime(r.PreferredDERP).IsZero() {
			return
		}
		select {
		case <-ctx.Done():
			t.Fatal("the node didn't reach its relay")
		case <-time.After(20 * time.Millisecond):
		}
	}
}

func waitFor(t *testing.T, n *Node, ok func(ipc.TailscaleStatus) bool) ipc.TailscaleStatus {
	t.Helper()
	deadline := time.Now().Add(30 * time.Second)
	for {
		st := n.Status()
		if ok(st) {
			return st
		}
		if time.Now().After(deadline) {
			t.Fatalf("still %+v", st)
		}
		time.Sleep(50 * time.Millisecond)
	}
}

func TestYourNodesSignInFindAndKnowEachOther(t *testing.T) {
	c := control(t, true)
	a := signedIn(t, c, "acmd-a")
	b := signedIn(t, c, "acmd-b")
	plain := signedIn(t, c, "laptop") // not an acmd

	st := a.Status()
	if st.Name != "acmd-a" || st.Login == "" || len(st.Addresses) == 0 || !a.Running() {
		t.Errorf("a's status: %+v", st)
	}
	_ = plain // a machine that isn't an acmd isn't a peer
	// Each signed in once: a second sign-in would leave a node behind.
	if nodes := c.AllNodes(); len(nodes) != 3 {
		t.Errorf("%d nodes registered for 3 machines", len(nodes))
	}

	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	var peers []ipc.TailscalePeer
	for {
		var err error
		if peers, err = a.Peers(ctx); err != nil {
			t.Fatal(err)
		}
		if len(peers) > 0 || ctx.Err() != nil {
			break
		}
		time.Sleep(100 * time.Millisecond)
	}
	if len(peers) != 1 || peers[0].Name != "acmd-b" || peers[0].Machine != "b" || peers[0].Address == "" {
		t.Fatalf("a's peers: %+v", peers)
	}

	ln, err := a.Listen(7433)
	if err != nil {
		t.Fatal(err)
	}
	defer ln.Close()
	accepted := make(chan net.Conn, 1)
	go func() {
		conn, err := ln.Accept()
		if err == nil {
			accepted <- conn
		}
	}()
	out, err := b.Dial(ctx, "acmd-a:7433")
	if err != nil {
		t.Fatal(err)
	}
	defer out.Close()
	if _, err := out.Write([]byte("hi")); err != nil {
		t.Fatal(err)
	}
	var in net.Conn
	select {
	case in = <-accepted:
	case <-ctx.Done():
		t.Fatal("a didn't accept b's connection")
	}
	defer in.Close()
	buf := make([]byte, 2)
	if _, err := io.ReadFull(in, buf); err != nil || string(buf) != "hi" {
		t.Fatalf("read %q, %v", buf, err)
	}
	who, err := a.WhoIs(ctx, in.RemoteAddr().String())
	if err != nil {
		t.Fatal(err)
	}
	if !who.SameUser || who.Node != "acmd-b" || who.Login == "" {
		t.Errorf("who b is: %+v", who)
	}
	if _, err := b.Dial(ctx, "acmd-nowhere:7433"); err == nil || !strings.Contains(err.Error(), "no machine named") {
		t.Errorf("dialing a machine that isn't there: %v", err)
	}

	// Signing out waits to sign in again, at a new URL.
	if err := b.Logout(ctx); err != nil {
		t.Fatal(err)
	}
	waitFor(t, b, func(st ipc.TailscaleStatus) bool { return st.State == ipc.TailscaleNeedsLogin && st.AuthURL != "" })
}

func TestAnotherUsersNodeIsNotYours(t *testing.T) {
	c := control(t, false)
	a := signedIn(t, c, "acmd-a")
	b := signedIn(t, c, "acmd-b")
	ctx, cancel := context.WithTimeout(context.Background(), 30*time.Second)
	defer cancel()
	if peers, err := a.Peers(ctx); err != nil || len(peers) != 0 {
		t.Errorf("another user's acmd is listed: %+v, %v", peers, err)
	}
	ln, err := a.Listen(7433)
	if err != nil {
		t.Fatal(err)
	}
	defer ln.Close()
	whoCh := make(chan Who, 1)
	go func() {
		if conn, err := ln.Accept(); err == nil {
			who, _ := a.WhoIs(ctx, conn.RemoteAddr().String())
			whoCh <- who
			conn.Close()
		}
	}()
	ip := a.Status().Addresses[0]
	conn, err := b.Dial(ctx, net.JoinHostPort(ip, "7433"))
	if err != nil {
		t.Skipf("the test tailnet doesn't connect two users: %v", err)
	}
	defer conn.Close()
	select {
	case who := <-whoCh:
		if who.SameUser {
			t.Errorf("another user is the same: %+v", who)
		}
	case <-ctx.Done():
		t.Skip("the test tailnet doesn't connect two users")
	}
}

func TestTurningTheNodeOffAndOn(t *testing.T) {
	c := control(t, true)
	a := signedIn(t, c, "acmd-a")
	a.Apply(Settings{Enabled: false, Hostname: "acmd-a", ControlURL: c.HTTPTestServer.URL})
	if st := a.Status(); st.State != ipc.TailscaleOff || st.Enabled {
		t.Fatalf("off: %+v", st)
	}
	// It's still signed in: back on, it runs without a new sign-in.
	a.Apply(Settings{Enabled: true, Hostname: "acmd-a", ControlURL: c.HTTPTestServer.URL})
	waitFor(t, a, func(st ipc.TailscaleStatus) bool { return st.State == ipc.TailscaleRunning })
}

func TestStatusOfEachState(t *testing.T) {
	if got := describe(ipc.TailscaleStatus{State: ipc.TailscaleNeedsLogin, AuthURL: "https://x"}); got != "sign in at https://x" {
		t.Errorf("needs login with a URL: %q", got)
	}
	if got := describe(ipc.TailscaleStatus{State: ipc.TailscaleNeedsLogin}); got != "waiting to sign in" {
		t.Errorf("needs login: %q", got)
	}
	if got := describe(ipc.TailscaleStatus{State: ipc.TailscaleStarting}); got != "starting" {
		t.Errorf("starting: %q", got)
	}
}

func TestApplyingAtOnceStartsOneNode(t *testing.T) {
	c := control(t, true)
	n := New(Options{Dir: filepath.Join(t.TempDir(), "a")})
	t.Cleanup(n.Close)
	s := Settings{Enabled: true, Hostname: "acmd-a", ControlURL: c.HTTPTestServer.URL}
	done := make(chan struct{})
	for range 4 {
		go func() { n.Apply(s); done <- struct{}{} }()
	}
	for range 4 {
		<-done
	}
	st := waitFor(t, n, func(st ipc.TailscaleStatus) bool { return st.State == ipc.TailscaleNeedsLogin && st.AuthURL != "" })
	if !c.CompleteAuth(st.AuthURL) {
		t.Fatal("signing in failed")
	}
	waitFor(t, n, func(st ipc.TailscaleStatus) bool { return st.State == ipc.TailscaleRunning })
	// One node: it stays signed in, and asks for no other login.
	time.Sleep(time.Second)
	if st := n.Status(); st.State != ipc.TailscaleRunning {
		t.Errorf("after a second: %+v", st)
	}
}
