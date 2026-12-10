package daemon

import (
	"context"
	"net"
	"net/http"
	"regexp"
	"sync"
	"time"

	"github.com/coder/websocket"

	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/term"
)

// A web page's terminal: a WebSocket per pane, whose binary messages are
// internal/term's protocol both ways, as a pane of the app speaks it on the
// session's own socket. A session on a Remote host has a socket here too, so
// it's the same for those.

const (
	// webTermGone and webTermEnded are how a page's terminal is closed: its
	// session has no terminal, or its program ended. Any other way, the page
	// attaches again.
	webTermGone  websocket.StatusCode = 4404
	webTermEnded websocket.StatusCode = 4410
	// webTermFrame is the most a page may send at once: term's largest frame.
	webTermFrame = 1<<20 + 5
)

var webSessionID = regexp.MustCompile(`^[A-Za-z0-9_-]+$`)

func (d *Daemon) webTerminal(daemon context.Context) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		ctx, _, cancel := d.webContext(daemon, r)
		defer cancel()
		id := r.PathValue("id")
		if err := d.allow(ctx, ipc.OpSessionAttach); err != nil || !webSessionID.MatchString(id) {
			http.Error(w, "there's no such session", http.StatusNotFound)
			return
		}
		c, err := acceptWeb(w, r)
		if err != nil {
			return
		}
		defer c.CloseNow() //nolint:errcheck // it's over either way
		c.SetReadLimit(webTermFrame)
		conn, err := net.DialTimeout("unix", d.cfg.Paths.HostSocket(id), 2*time.Second) // #nosec G704 -- a unix socket in acmd's own folder, its name checked above
		if err != nil {
			_ = c.Close(webTermGone, "the session's terminal isn't running")
			return
		}
		page := &webPane{Conn: websocket.NetConn(context.WithoutCancel(ctx), c, websocket.MessageBinary), c: c}
		relay := term.NewRelay(page, conn, term.RelayQueue)
		page.ended = relay.Ended
		defer context.AfterFunc(ctx, func() { _ = relay.Close() })()
		var alive sync.WaitGroup
		alive.Go(func() { d.webAlive(ctx, c, cancel) })
		relay.Run()
		cancel()
		alive.Wait()
	}
}

// webPane is a page's end of a relay: closing it says why.
type webPane struct {
	net.Conn
	c     *websocket.Conn
	ended func() bool
}

func (p *webPane) Close() error {
	if p.ended() {
		return p.c.Close(webTermEnded, "the session's program ended")
	}
	return p.c.Close(websocket.StatusGoingAway, "")
}
