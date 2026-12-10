package host

import (
	"context"
	"errors"
	"net"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/remote/identity"
	"github.com/brettmostert/agent-command/internal/remote/tailnet"
	"github.com/brettmostert/agent-command/internal/remote/wire"
)

// fakeTailnet is a Tailscale node for tests: its "tailnet" is a listener on
// localhost, and who each connection is comes from who.
type fakeTailnet struct {
	mu      sync.Mutex
	state   string
	who     tailnet.Who
	whoErr  error
	ln      net.Listener
	listens int
}

func (n *fakeTailnet) Status() ipc.TailscaleStatus {
	n.mu.Lock()
	defer n.mu.Unlock()
	return ipc.TailscaleStatus{Enabled: true, State: n.state, Name: "acmd-studio"}
}

func (n *fakeTailnet) Listen(int) (net.Listener, error) {
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	n.mu.Lock()
	n.ln = ln
	n.listens++
	n.mu.Unlock()
	return ln, err
}

func (n *fakeTailnet) WhoIs(context.Context, string) (tailnet.Who, error) {
	n.mu.Lock()
	defer n.mu.Unlock()
	return n.who, n.whoErr
}

func (n *fakeTailnet) set(state string, who tailnet.Who) {
	n.mu.Lock()
	n.state, n.who = state, who
	n.mu.Unlock()
}

func (n *fakeTailnet) addr() string {
	n.mu.Lock()
	defer n.mu.Unlock()
	return n.ln.Addr().String()
}

func tailnetFixture(t *testing.T, who tailnet.Who) (*fixture, *fakeTailnet) {
	t.Helper()
	tn := &fakeTailnet{state: ipc.TailscaleRunning, who: who}
	f := newFixture(t, false)
	f.h.Close()
	f.tailnet = tn
	f.set("remote.host", "enabled", true)
	f.h = f.newHost()
	return f, tn
}

// dialTailnet connects as id through the fake tailnet.
func (f *fixture) dialTailnet(tn *fakeTailnet, id *identity.Identity) (*wire.Conn, error) {
	f.t.Helper()
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	c, err := wire.Dial(ctx, tn.addr(), id, f.h.Status().Fingerprint, wire.Hello{Version: "0.59.1", Name: "laptop"})
	if c != nil {
		f.t.Cleanup(func() { _ = c.Close() })
	}
	return c, err
}

func TestYourOwnClientGetsInThroughTheTailnet(t *testing.T) {
	f, tn := tailnetFixture(t, tailnet.Who{Login: "you@example.com", Node: "acmd-laptop", SameUser: true})
	st := f.h.Status()
	if st.Tailnet != "acmd-studio:7433" || !st.Listening {
		t.Fatalf("status: %+v", st)
	}
	laptop := f.client("laptop")
	c, err := f.dialTailnet(tn, laptop)
	if err != nil {
		t.Fatalf("the same Tailscale user: %v", err)
	}
	clients := f.h.Clients()
	if len(clients) != 1 || clients[0].Name != "laptop" || clients[0].Fingerprint != laptop.Fingerprint() || clients[0].Scope != "act" {
		t.Errorf("clients: %+v", clients)
	}
	if len(f.h.Requests()) != 0 {
		t.Errorf("a request was left: %+v", f.h.Requests())
	}
	if !strings.Contains(f.logs.String(), "the same Tailscale user (you@example.com)") {
		t.Errorf("log: %s", f.logs)
	}
	eventually(t, "the connection to count", func() bool { return f.h.Status().Connected == 1 })

	// The node leaving the tailnet drops the tailnet's connections.
	tn.set(ipc.TailscaleOff, tailnet.Who{})
	f.h.Reload()
	waitDone(t, c, "the node left the tailnet")
	if st := f.h.Status(); st.Tailnet != "" || st.Connected != 0 {
		t.Errorf("after leaving: %+v", st)
	}
	// And coming back listens again.
	tn.set(ipc.TailscaleRunning, tailnet.Who{SameUser: true, Node: "acmd-laptop"})
	f.h.Reload()
	if _, err := f.dialTailnet(tn, laptop); err != nil {
		t.Fatalf("back on the tailnet: %v", err)
	}
}

func TestAnotherTailscaleUserLeavesARequest(t *testing.T) {
	f, tn := tailnetFixture(t, tailnet.Who{Login: "someone@example.com", Node: "acmd-theirs"})
	_, err := f.dialTailnet(tn, f.client("theirs"))
	if !errors.Is(err, wire.ErrPending) {
		t.Fatalf("another user: %v", err)
	}
	if len(f.h.Clients()) != 0 || len(f.h.Requests()) != 1 {
		t.Errorf("clients %+v, requests %+v", f.h.Clients(), f.h.Requests())
	}
	// When Tailscale can't say who it is, it's a request too.
	tn.mu.Lock()
	tn.who, tn.whoErr = tailnet.Who{SameUser: true}, errors.New("no such peer")
	tn.mu.Unlock()
	if _, err := f.dialTailnet(tn, f.client("unknown")); !errors.Is(err, wire.ErrPending) {
		t.Fatalf("unknown: %v", err)
	}
}

func TestARevokedClientStaysOutEvenAsTheSameUser(t *testing.T) {
	f, tn := tailnetFixture(t, tailnet.Who{Node: "acmd-laptop", SameUser: true})
	laptop := f.client("laptop")
	c, err := f.dialTailnet(tn, laptop)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := f.h.Revoke("laptop"); err != nil {
		t.Fatal(err)
	}
	waitDone(t, c, "revoked")
	if _, err := f.dialTailnet(tn, laptop); !errors.Is(err, wire.ErrPending) {
		t.Fatalf("revoked, then again: %v", err)
	}
	// It's remembered across a restart.
	f.h.Close()
	f.h = f.newHost()
	if _, err := f.dialTailnet(tn, laptop); !errors.Is(err, wire.ErrPending) {
		t.Fatalf("after a restart: %v", err)
	}
	// Approving it lets it in again, and forgets the revoke.
	reqs := f.h.Requests()
	if len(reqs) != 1 {
		t.Fatalf("requests: %+v", reqs)
	}
	if _, err := f.h.Approve(reqs[0].ID, "laptop"); err != nil {
		t.Fatal(err)
	}
	if _, err := f.h.Revoke("laptop"); err != nil {
		t.Fatal(err)
	}
	if _, err := f.h.Authorize(laptop.Fingerprint(), "laptop"); err != nil {
		t.Fatal(err)
	}
	if _, err := f.h.Revoke("laptop"); err != nil {
		t.Fatal(err)
	}
	f.h.mu.Lock()
	n := len(f.h.st.Revoked)
	f.h.mu.Unlock()
	if n != 1 {
		t.Errorf("revoked %d times over: kept %d", 3, n)
	}
}

func TestTheTailnetNeedsHostingAndARunningNode(t *testing.T) {
	tn := &fakeTailnet{state: ipc.TailscaleNeedsLogin}
	f := newFixture(t, false)
	f.h.Close()
	f.tailnet = tn
	f.h = f.newHost()
	if st := f.h.Status(); st.Tailnet != "" || st.Listening {
		t.Errorf("Hosting off: %+v", st)
	}
	f.set("remote.host", "enabled", true)
	f.h.Reload()
	if st := f.h.Status(); st.Tailnet != "" {
		t.Errorf("the node isn't signed in: %+v", st)
	}
	tn.set(ipc.TailscaleRunning, tailnet.Who{})
	f.h.Reload()
	f.h.Reload() // again changes nothing
	if st := f.h.Status(); st.Tailnet == "" {
		t.Errorf("running: %+v", st)
	}
	if tn.listens != 1 {
		t.Errorf("listened %d times", tn.listens)
	}
	f.set("remote.host", "enabled", false)
	f.h.Reload()
	if st := f.h.Status(); st.Tailnet != "" {
		t.Errorf("Hosting off again: %+v", st)
	}
}

// failingTailnet can't listen.
type failingTailnet struct{ fakeTailnet }

func (*failingTailnet) Listen(int) (net.Listener, error) { return nil, errors.New("no netstack") }

func TestATailnetThatCantListenIsLogged(t *testing.T) {
	f := newFixture(t, false)
	f.h.Close()
	f.tailnet = &failingTailnet{fakeTailnet{state: ipc.TailscaleRunning}}
	f.set("remote.host", "enabled", true)
	f.h = f.newHost()
	if st := f.h.Status(); st.Tailnet != "" || !st.Listening {
		t.Errorf("status: %+v", st)
	}
	if !strings.Contains(f.logs.String(), "can't listen on the tailnet: no netstack") {
		t.Errorf("log: %s", f.logs)
	}
}
