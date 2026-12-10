package client

import (
	"context"
	"errors"
	"net"
	"strings"
	"testing"

	"github.com/brettmostert/agent-command/internal/config"
	"github.com/brettmostert/agent-command/internal/ipc"
)

// fakeTailnet reaches nodes by name: each is a host's address on localhost.
type fakeTailnet map[string]string

func (n fakeTailnet) Dial(ctx context.Context, address string) (net.Conn, error) {
	host, _, err := net.SplitHostPort(address)
	if err != nil {
		return nil, err
	}
	to, ok := n[host]
	if !ok {
		return nil, errors.New("no such node")
	}
	var d net.Dialer
	return d.DialContext(ctx, "tcp", to)
}

func TestAHostAddedFromTheTailnetIsPinnedAndConnects(t *testing.T) {
	r := newRemoteHost(t, "studio")
	l := newLaptop(t, func(o *Options) { o.Tailnet = fakeTailnet{"acmd-studio": r.addr()} })
	r.authorize(l.fingerprint())
	ctx := context.Background()

	st, err := l.c.AddTailnetHost(ctx, "studio", "acmd-studio:7433")
	if err != nil {
		t.Fatal(err)
	}
	if st.Fingerprint != r.fingerprint() || !st.Tailnet || st.Address != "acmd-studio:7433" {
		t.Errorf("added: %+v", st)
	}
	saved, _ := l.data.KnownHosts()
	if len(saved) != 1 || saved[0] != (config.KnownHost{Name: "studio", Address: "acmd-studio:7433", Fingerprint: r.fingerprint(), Tailnet: true}) {
		t.Errorf("saved: %+v", saved)
	}
	eventually(t, "studio to connect through the tailnet", func() bool { return l.state("studio").State == ipc.HostConnected })
	if got := l.c.TailnetHosts(); got["studio"] != "acmd-studio:7433" || len(got) != 1 {
		t.Errorf("tailnet hosts: %v", got)
	}

	// Its name is taken now.
	if _, err := l.c.AddTailnetHost(ctx, "studio", "acmd-studio:7433"); err == nil || !strings.Contains(err.Error(), "already") {
		t.Errorf("added twice: %v", err)
	}
	// A node with no acmd listening can't be added.
	if _, err := l.c.AddTailnetHost(ctx, "nowhere", "acmd-nowhere:7433"); err == nil || !strings.Contains(err.Error(), "can't reach acmd on acmd-nowhere") {
		t.Errorf("a node that isn't there: %v", err)
	}
}

func TestATailnetHostWithTailscaleOffHere(t *testing.T) {
	r := newRemoteHost(t, "studio")
	l := newLaptop(t)
	if _, err := l.c.AddTailnetHost(context.Background(), "studio", "acmd-studio:7433"); err == nil || !strings.Contains(err.Error(), "Tailscale is off here") {
		t.Errorf("adding: %v", err)
	}
	// One that's known already says why it can't connect.
	must(t, l.data.SaveKnownHost("", config.KnownHost{Name: "studio", Address: "acmd-studio:7433", Fingerprint: r.fingerprint(), Tailnet: true}))
	l.c.Close()
	l.start()
	eventually(t, "studio to fail", func() bool {
		return strings.Contains(l.state("studio").Error, "Tailscale is off here")
	})
}
