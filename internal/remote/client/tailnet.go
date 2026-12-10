package client

import (
	"context"
	"errors"
	"net"
	"strings"

	"github.com/brettmostert/agent-command/internal/config"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/remote/identity"
	"github.com/brettmostert/agent-command/internal/remote/wire"
)

// Tailnet is what the client needs of acmd's Tailscale node.
type Tailnet interface {
	// Dial connects to address on the tailnet: a node's name or tailnet
	// IP, and a port.
	Dial(ctx context.Context, address string) (net.Conn, error)
}

// ErrNoTailnet is a host reached through the tailnet while this machine
// has no Tailscale node.
var ErrNoTailnet = errors.New("this host is on your tailnet, and Tailscale is off here: turn it on in Settings → Remote, or with acmd remote tailscale on")

// dialTailnet connects to a host through the tailnet, and runs acmd's own
// handshake over it, as wire.Dial does over TCP.
func (c *Client) dialTailnet(ctx context.Context, addr string, id *identity.Identity, pinned string, hello wire.Hello) (*wire.Conn, error) {
	if c.o.Tailnet == nil {
		return nil, &localError{ErrNoTailnet}
	}
	raw, err := c.o.Tailnet.Dial(ctx, addr)
	if err != nil {
		return nil, err
	}
	return wire.Handshake(ctx, raw, id, pinned, hello)
}

// AddTailnetHost adds a host on your tailnet as a known host, under name.
// Address is its node's name and port. Its fingerprint is the one it shows
// on the tailnet: only the node Tailscale names can answer there, so the
// caller checks first that the node is yours.
func (c *Client) AddTailnetHost(ctx context.Context, name, address string) (ipc.RemoteHost, error) {
	id, err := c.ensureIdentity()
	if err != nil {
		return ipc.RemoteHost{}, err
	}
	fp, err := c.tailnetFingerprint(ctx, address, id)
	if err != nil {
		return ipc.RemoteHost{}, err
	}
	c.cfgMu.Lock()
	defer c.cfgMu.Unlock()
	hosts, err := c.knownHosts()
	if err != nil {
		return ipc.RemoteHost{}, err
	}
	kh, err := checkHost(config.KnownHost{Name: name, Address: address, Fingerprint: fp, Tailnet: true}, hosts, "")
	if err != nil {
		return ipc.RemoteHost{}, err
	}
	if err := c.o.Data.SaveKnownHost("", kh); err != nil {
		return ipc.RemoteHost{}, err
	}
	if err := c.reloadLocked(); err != nil {
		return ipc.RemoteHost{}, err
	}
	c.o.Log.Printf("remote host %s: added from the tailnet at %s, pinned to %s", kh.Name, address, fp)
	return c.Host(kh.Name)
}

// ensureIdentity is the client identity, made now if no host has needed it
// yet.
func (c *Client) ensureIdentity() (*identity.Identity, error) {
	r := config.DefaultRemote()
	if c.o.Settings != nil {
		r = c.o.Settings()
	}
	c.mu.Lock()
	if c.id == nil {
		c.id, c.idErr = identity.Resolve(r.Client.Cert, r.Client.Key, c.o.IdentityDir)
		c.idKey = [2]string{r.Client.Cert, r.Client.Key}
	}
	c.mu.Unlock()
	return c.identity()
}

// tailnetFingerprint is the fingerprint the acmd at address shows. With
// nothing pinned the handshake stops at the host's cert, which says it.
func (c *Client) tailnetFingerprint(ctx context.Context, address string, id *identity.Identity) (string, error) {
	_, err := c.dialTailnet(ctx, address, id, "", wire.Hello{Version: c.o.Version, Name: id.CommonName})
	var fe *wire.FingerprintError
	if errors.As(err, &fe) && fe.Got != "" {
		return fe.Got, nil
	}
	if err == nil {
		err = errors.New("the host accepted no fingerprint")
	}
	host, _, _ := strings.Cut(address, ":")
	return "", wire.Errorf(ipc.CodeHostUnreachable, "can't reach acmd on %s: %v (is Hosting on there?)", host, err)
}

// TailnetHosts are the known hosts reached through the tailnet, by name,
// with their addresses.
func (c *Client) TailnetHosts() map[string]string {
	c.cfgMu.Lock()
	defer c.cfgMu.Unlock()
	hosts, err := c.knownHosts()
	if err != nil {
		return nil
	}
	out := map[string]string{}
	for _, h := range hosts {
		if h.Tailnet {
			out[h.Name] = h.Address
		}
	}
	return out
}
