// Package tailnet is acmd's own node on a tailnet: tsnet, Tailscale's Go
// package, in the daemon's process, with nothing else to install. Hosting
// listens on it, Tailscale says who each connection comes from, and the
// client dials known hosts through it.
//
// The node signs in once, in a browser, at the URL Status gives; its state
// is kept in Options.Dir, so it stays signed in across restarts until its
// key expires or it's signed out. Its logs stay here: nothing is uploaded to
// Tailscale.
package tailnet

import (
	"cmp"
	"context"
	"errors"
	"fmt"
	"io"
	"log"
	"net"
	"net/netip"
	"os"
	"slices"
	"strconv"
	"strings"
	"sync"
	"time"

	"tailscale.com/client/local"
	"tailscale.com/envknob"
	"tailscale.com/ipn"
	"tailscale.com/ipn/ipnstate"
	"tailscale.com/logtail"
	"tailscale.com/tailcfg"
	"tailscale.com/tsnet"

	"github.com/brettmostert/agent-command/internal/ipc"
)

// Prefix starts the name of every acmd node, which is how a client finds
// your other acmds among your tailnet's machines.
const Prefix = "acmd-"

// LogEnv, set to anything, puts the node's own detailed logs in the daemon
// log, to find out why it can't connect.
const LogEnv = "ACMD_TAILSCALE_LOG"

// Settings are [remote.tailscale], as the node follows them.
type Settings struct {
	Enabled    bool
	Hostname   string // "" is DefaultHostname
	ControlURL string // "" is Tailscale's
}

// Options configure a Node.
type Options struct {
	// Dir keeps the node's state: its keys, and that it's signed in.
	Dir string
	Log *log.Logger
	// OnChange is called after the node's status changes.
	OnChange func()
	// Machine is this machine's name (os.Hostname by default).
	Machine func() (string, error)
	// Refresh is how often the status is read again besides when Tailscale
	// says it changed, to notice a key that expired (1 min).
	Refresh time.Duration
}

// Who is the Tailscale user and node behind a connection.
type Who struct {
	Login string // the user's login name
	Node  string // the node's name
	// SameUser is a node owned by the user this node is signed in as. A
	// tagged node has no user, so it's never the same.
	SameUser bool
}

// Node is acmd's tailnet node. Its methods are safe to call at once.
type Node struct {
	o Options

	applying sync.Mutex // one Apply at a time: two nodes must never share Dir

	mu      sync.Mutex
	set     Settings
	srv     *tsnet.Server
	lc      *local.Client
	cancel  context.CancelFunc
	done    chan struct{}
	st      ipc.TailscaleStatus
	self    tailcfg.UserID
	asked   bool // a login URL was asked for, in this spell of needing one
	ran     bool // it has run since it started: a sign-in now is a new one
	closed  bool
	started bool
}

var noUpload sync.Once

// New makes a Node, off until Apply turns it on.
func New(o Options) *Node {
	if o.Log == nil {
		o.Log = log.New(io.Discard, "", 0)
	}
	if o.Machine == nil {
		o.Machine = os.Hostname
	}
	if o.Refresh == 0 {
		o.Refresh = time.Minute
	}
	return &Node{o: o, st: ipc.TailscaleStatus{State: ipc.TailscaleOff}}
}

// DefaultHostname is the node's name unless you choose one: "acmd-" and the
// machine's name, as a DNS label ("Brett's MacBook.local" is
// "acmd-bretts-macbook").
func DefaultHostname(machine string) string {
	machine, _, _ = strings.Cut(machine, ".")
	var b strings.Builder
	dash := false
	for _, r := range strings.ToLower(machine) {
		switch {
		case r >= 'a' && r <= 'z', r >= '0' && r <= '9':
			b.WriteRune(r)
			dash = false
		case r == '\'' || r == '’':
		default:
			if !dash && b.Len() > 0 {
				b.WriteByte('-')
				dash = true
			}
		}
	}
	name := strings.TrimSuffix(b.String(), "-")
	if name == "" {
		name = "machine"
	}
	return (Prefix + name)[:min(63, len(Prefix)+len(name))]
}

func (n *Node) hostname(s Settings) string {
	if h := strings.TrimSpace(s.Hostname); h != "" {
		return h
	}
	m, _ := n.o.Machine()
	return DefaultHostname(m)
}

// Apply follows s: it starts the node, stops it, or restarts it when its
// name or coordination server changed.
func (n *Node) Apply(s Settings) {
	n.applying.Lock()
	defer n.applying.Unlock()
	n.mu.Lock()
	if n.closed || (s == n.set && (n.started || !s.Enabled)) {
		n.mu.Unlock()
		return
	}
	stop := n.stopLocked()
	n.set = s
	if !s.Enabled {
		n.st = ipc.TailscaleStatus{State: ipc.TailscaleOff}
		n.mu.Unlock()
		stop()
		n.o.Log.Printf("tailscale: off")
		n.changed()
		return
	}
	n.mu.Unlock()
	stop()
	n.start(s)
}

func (n *Node) start(s Settings) {
	noUpload.Do(func() {
		// Its logs stay in this machine's: none go to Tailscale's servers.
		envknob.SetNoLogsNoSupport()
		logtail.Disable()
	})
	host := n.hostname(s)
	n.mu.Lock()
	n.started = true
	n.st = ipc.TailscaleStatus{Enabled: true, State: ipc.TailscaleStarting, Name: host}
	n.mu.Unlock()
	n.changed()
	if err := os.MkdirAll(n.o.Dir, 0o700); err != nil {
		n.fail(fmt.Errorf("its state folder: %w", err))
		return
	}
	logf := func(string, ...any) {}
	if os.Getenv(LogEnv) != "" {
		logf = func(format string, a ...any) { n.o.Log.Printf("tailscale: tsnet: "+format, a...) }
	}
	srv := &tsnet.Server{Dir: n.o.Dir, Hostname: host, ControlURL: s.ControlURL,
		Logf:     logf,
		UserLogf: func(format string, a ...any) { n.o.Log.Printf("tailscale: "+format, a...) }}
	if err := srv.Start(); err != nil {
		_ = srv.Close()
		n.fail(err)
		return
	}
	lc, err := srv.LocalClient()
	if err != nil {
		_ = srv.Close()
		n.fail(err)
		return
	}
	ctx, cancel := context.WithCancel(context.Background())
	done := make(chan struct{})
	n.mu.Lock()
	if n.closed || n.set != s {
		n.mu.Unlock()
		cancel()
		_ = srv.Close()
		return
	}
	n.srv, n.lc, n.cancel, n.done = srv, lc, cancel, done
	n.mu.Unlock()
	n.o.Log.Printf("tailscale: started as %s", host)
	go n.watch(ctx, lc, done)
}

func (n *Node) fail(err error) {
	n.mu.Lock()
	n.st.State, n.st.Error = ipc.TailscaleError, err.Error()
	n.mu.Unlock()
	n.o.Log.Printf("tailscale: can't start: %v", err)
	n.changed()
}

// watch follows the node's state until ctx ends.
func (n *Node) watch(ctx context.Context, lc *local.Client, done chan struct{}) {
	defer close(done)
	updates := make(chan struct{}, 1)
	go func() {
		for ctx.Err() == nil {
			w, err := lc.WatchIPNBus(ctx, ipn.NotifyInitialState)
			if err != nil {
				select {
				case <-ctx.Done():
					return
				case <-time.After(time.Second):
					continue
				}
			}
			for {
				msg, err := w.Next()
				if err != nil {
					_ = w.Close()
					break
				}
				if msg.State != nil || msg.BrowseToURL != nil || msg.LoginFinished != nil || msg.ErrMessage != nil {
					select {
					case updates <- struct{}{}:
					default:
					}
				}
			}
		}
	}()
	tick := time.NewTicker(n.o.Refresh)
	defer tick.Stop()
	for {
		n.refresh(ctx, lc)
		select {
		case <-ctx.Done():
			return
		case <-updates:
		case <-tick.C:
		}
	}
}

// refresh reads the node's status, and asks for a login URL when it needs
// one and has none.
func (n *Node) refresh(ctx context.Context, lc *local.Client) {
	ts, err := lc.StatusWithoutPeers(ctx)
	if err != nil {
		if ctx.Err() == nil {
			n.o.Log.Printf("tailscale: status: %v", err)
		}
		return
	}
	st := statusOf(ts)
	n.mu.Lock()
	if n.lc != lc {
		n.mu.Unlock()
		return
	}
	st.Name = cmp.Or(st.Name, n.st.Name)
	if ts.Self != nil {
		n.self = ts.Self.UserID
	}
	// tsnet asks for a login URL when it starts. Asking again then would
	// register the node a second time, so only a node that ran and then
	// needs to sign in again (signed out, or its key expired) asks.
	ask := st.State == ipc.TailscaleNeedsLogin && st.AuthURL == "" && !n.asked && n.ran
	n.asked = st.State == ipc.TailscaleNeedsLogin && (n.asked || ask)
	n.ran = n.ran || st.State == ipc.TailscaleRunning
	changed := !equal(st, n.st)
	if changed && st.State != n.st.State {
		n.o.Log.Printf("tailscale: %s", describe(st))
	}
	n.st = st
	n.mu.Unlock()
	if ask {
		if err := lc.StartLoginInteractive(ctx); err != nil && ctx.Err() == nil {
			n.o.Log.Printf("tailscale: asking for a login: %v", err)
		}
	}
	if changed {
		n.changed()
	}
}

func describe(st ipc.TailscaleStatus) string {
	switch st.State {
	case ipc.TailscaleRunning:
		return fmt.Sprintf("on %s as %s (%s)", cmp.Or(st.Tailnet, "the tailnet"), st.Name, st.Login)
	case ipc.TailscaleNeedsLogin:
		if st.AuthURL != "" {
			return "sign in at " + st.AuthURL
		}
		return cmp.Or(st.Error, "waiting to sign in")
	}
	return st.State
}

func equal(a, b ipc.TailscaleStatus) bool {
	return a.Enabled == b.Enabled && a.State == b.State && a.AuthURL == b.AuthURL && a.Login == b.Login && a.Tailnet == b.Tailnet &&
		a.Name == b.Name && a.DNSName == b.DNSName && slices.Equal(a.Addresses, b.Addresses) && a.KeyExpiry.Equal(b.KeyExpiry) && a.Error == b.Error
}

// statusOf is the node's status as acmd shows it.
func statusOf(ts *ipnstate.Status) ipc.TailscaleStatus {
	st := ipc.TailscaleStatus{Enabled: true}
	switch ts.BackendState {
	case ipn.Running.String():
		st.State = ipc.TailscaleRunning
	case ipn.NeedsLogin.String():
		st.State, st.AuthURL = ipc.TailscaleNeedsLogin, ts.AuthURL
	case ipn.NeedsMachineAuth.String():
		st.State = ipc.TailscaleNeedsLogin
		st.Error = "signed in: waiting for an admin to approve this machine in the Tailscale admin console"
	default:
		st.State = ipc.TailscaleStarting
	}
	if ts.CurrentTailnet != nil {
		st.Tailnet = ts.CurrentTailnet.Name
	}
	if s := ts.Self; s != nil && st.State != ipc.TailscaleNeedsLogin {
		st.Name, st.DNSName = s.HostName, strings.TrimSuffix(s.DNSName, ".")
		if u, ok := ts.User[s.UserID]; ok {
			st.Login = u.LoginName
		}
		for _, a := range s.TailscaleIPs {
			st.Addresses = append(st.Addresses, a.String())
		}
		if s.KeyExpiry != nil {
			st.KeyExpiry = *s.KeyExpiry
		}
	}
	return st
}

// Status is the node's status now.
func (n *Node) Status() ipc.TailscaleStatus {
	n.mu.Lock()
	defer n.mu.Unlock()
	st := n.st
	st.Addresses = slices.Clone(st.Addresses)
	return st
}

// Running reports whether the node is on the tailnet.
func (n *Node) Running() bool {
	n.mu.Lock()
	defer n.mu.Unlock()
	return n.st.State == ipc.TailscaleRunning
}

// ErrNotRunning is a call that needs the node on the tailnet when it isn't.
var ErrNotRunning = errors.New("acmd's Tailscale node isn't on the tailnet: turn it on, and sign in")

func (n *Node) running() (*tsnet.Server, *local.Client, error) {
	n.mu.Lock()
	defer n.mu.Unlock()
	if n.st.State != ipc.TailscaleRunning || n.srv == nil {
		return nil, nil, ErrNotRunning
	}
	return n.srv, n.lc, nil
}

// Listen listens on port on the tailnet.
func (n *Node) Listen(port int) (net.Listener, error) {
	srv, _, err := n.running()
	if err != nil {
		return nil, err
	}
	return srv.Listen("tcp", ":"+strconv.Itoa(port))
}

// Dial connects to address on the tailnet: a node's name or tailnet IP, and
// a port.
func (n *Node) Dial(ctx context.Context, address string) (net.Conn, error) {
	srv, lc, err := n.running()
	if err != nil {
		return nil, err
	}
	host, port, err := net.SplitHostPort(address)
	if err != nil {
		return nil, err
	}
	if _, err := netip.ParseAddr(host); err != nil {
		ts, err := lc.Status(ctx)
		if err != nil {
			return nil, err
		}
		ip, ok := Resolve(ts, host)
		if !ok {
			return nil, fmt.Errorf("there's no machine named %q on your tailnet: is its acmd on, and signed in to Tailscale?", host)
		}
		address = net.JoinHostPort(ip, port)
	}
	return srv.Dial(ctx, "tcp", address)
}

// Resolve finds a peer by its name ("acmd-studio"), its MagicDNS name, or
// that name's first label, and returns its tailnet IPv4 address (else its
// first).
func Resolve(ts *ipnstate.Status, name string) (string, bool) {
	name = strings.TrimSuffix(name, ".")
	for _, p := range ts.Peer {
		dns := strings.TrimSuffix(p.DNSName, ".")
		label, _, _ := strings.Cut(dns, ".")
		if !strings.EqualFold(p.HostName, name) && !strings.EqualFold(dns, name) && !strings.EqualFold(label, name) {
			continue
		}
		if ip, ok := ipOf(p); ok {
			return ip, true
		}
	}
	return "", false
}

// ipOf is a peer's tailnet IPv4 address, else its first.
func ipOf(p *ipnstate.PeerStatus) (string, bool) {
	if len(p.TailscaleIPs) == 0 {
		return "", false
	}
	ip := p.TailscaleIPs[0]
	for _, a := range p.TailscaleIPs {
		if a.Is4() {
			ip = a
			break
		}
	}
	return ip.String(), true
}

// WhoIs says who a connection from addr (ip:port on the tailnet) comes
// from.
func (n *Node) WhoIs(ctx context.Context, addr string) (Who, error) {
	_, lc, err := n.running()
	if err != nil {
		return Who{}, err
	}
	r, err := lc.WhoIs(ctx, addr)
	if err != nil {
		return Who{}, err
	}
	n.mu.Lock()
	self := n.self
	n.mu.Unlock()
	return whoOf(r.Node, r.UserProfile, self), nil
}

func whoOf(node *tailcfg.Node, user *tailcfg.UserProfile, self tailcfg.UserID) Who {
	var w Who
	if user != nil {
		w.Login = user.LoginName
	}
	if node != nil {
		w.Node = node.Hostinfo.Hostname()
		if w.Node == "" {
			w.Node = node.ComputedName
		}
		w.SameUser = self != 0 && !node.IsTagged() && node.User == self
	}
	return w
}

// Peers are your other acmds on the tailnet: nodes named "acmd-…", signed
// in as the same Tailscale user as this one.
func (n *Node) Peers(ctx context.Context) ([]ipc.TailscalePeer, error) {
	_, lc, err := n.running()
	if err != nil {
		return nil, err
	}
	ts, err := lc.Status(ctx)
	if err != nil {
		return nil, err
	}
	return PeersOf(ts), nil
}

// PeersOf are the acmd nodes in ts that belong to its own user, by name.
func PeersOf(ts *ipnstate.Status) []ipc.TailscalePeer {
	if ts.Self == nil {
		return nil
	}
	var out []ipc.TailscalePeer
	for _, p := range ts.Peer {
		tagged := p.Tags != nil && p.Tags.Len() > 0
		if p.UserID != ts.Self.UserID || tagged || p.AltSharerUserID != 0 || !hasPrefixFold(p.HostName, Prefix) {
			continue
		}
		tp := ipc.TailscalePeer{Name: p.HostName, Machine: p.HostName[len(Prefix):], DNSName: strings.TrimSuffix(p.DNSName, "."),
			OS: p.OS, Online: p.Online}
		tp.Address, _ = ipOf(p)
		out = append(out, tp)
	}
	slices.SortFunc(out, func(a, b ipc.TailscalePeer) int { return strings.Compare(a.Name, b.Name) })
	return out
}

func hasPrefixFold(s, prefix string) bool {
	return len(s) > len(prefix) && strings.EqualFold(s[:len(prefix)], prefix)
}

// Logout signs the node out of its tailnet. It then waits to sign in again,
// at a new URL.
func (n *Node) Logout(ctx context.Context) error {
	n.mu.Lock()
	lc := n.lc
	n.mu.Unlock()
	if lc == nil {
		return ErrNotRunning
	}
	if err := lc.Logout(ctx); err != nil {
		return err
	}
	n.o.Log.Printf("tailscale: signed out")
	return nil
}

// stopLocked takes the node down, and returns a function that waits for it
// (n.mu is held).
func (n *Node) stopLocked() func() {
	srv, cancel, done := n.srv, n.cancel, n.done
	n.srv, n.lc, n.cancel, n.done, n.started, n.asked, n.ran = nil, nil, nil, nil, false, false, false
	return func() {
		if cancel != nil {
			cancel()
		}
		if srv != nil {
			_ = srv.Close()
		}
		if done != nil {
			<-done
		}
	}
}

// Close takes the node off the tailnet. It stays signed in, for next time.
func (n *Node) Close() {
	n.applying.Lock()
	defer n.applying.Unlock()
	n.mu.Lock()
	n.closed = true
	stop := n.stopLocked()
	n.mu.Unlock()
	stop()
}

func (n *Node) changed() {
	if n.o.OnChange != nil {
		n.o.OnChange()
	}
}
