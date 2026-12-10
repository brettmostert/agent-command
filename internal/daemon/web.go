package daemon

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"sync"
	"time"

	"github.com/coder/websocket"

	"github.com/brettmostert/agent-command/internal/config"
	"github.com/brettmostert/agent-command/internal/errcode"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/web"
)

// The web UI's transport (design 6.12): internal/web checks who connects, and
// its page's WebSocket carries the socket's own requests, replies and events
// to the one dispatcher. Its caller is the user on this machine, as on the
// socket, with the browser's pid for inbox.permission_answers.

const (
	// webInFlight is how many of a page's requests run at once; others wait.
	webInFlight = 32
	// webWriteTimeout is how long a page may take to read a message.
	webWriteTimeout = 30 * time.Second
	// webPing finds a page that has gone without saying so.
	webPing = 30 * time.Second
)

func (d *Daemon) startWeb(ctx context.Context) {
	d.web = web.New(web.Options{
		Settings: func() config.Web { return d.config().Web },
		Sockets:  map[string]http.HandlerFunc{"GET /ws": d.webSocket(ctx), "GET /term/{id}": d.webTerminal(ctx)},
		Owner:    d.cfg.WebOwner,
		Log:      d.cfg.Log,
		OnChange: d.changes.bump,
	})
	d.web.Reload()
}

func (d *Daemon) webStatus() *ipc.WebStatus {
	if d.web == nil {
		return nil
	}
	st := d.web.Status()
	return &st
}

// webHealth warns when the web UI is on but can't listen: it doesn't move to
// another port by itself, as that would break a bookmark.
func webHealth(st *ipc.WebStatus) *ipc.Health {
	if st == nil || !st.Enabled || st.Listening {
		return nil
	}
	return &ipc.Health{ID: ipc.HealthWebPort, Severity: ipc.HealthWarning, Title: "The web UI can't start",
		Detail: fmt.Sprintf("It's on, but acmd can't listen on port %d: %s.", st.Port, st.Error),
		Fix:    &ipc.HealthFix{Step: "Stop what uses the port, or choose another one: acmd web on --port <port>."}}
}

// webContext is a page's request context: it ends with the daemon, and its
// caller is the user on this machine.
func (d *Daemon) webContext(daemon context.Context, r *http.Request) (context.Context, *caller, context.CancelFunc) {
	who := &caller{local: true, pid: web.PID(r.Context())}
	ctx, cancel := context.WithCancel(context.WithValue(r.Context(), callerKey{}, who))
	stop := context.AfterFunc(daemon, cancel)
	return ctx, who, func() { stop(); cancel() }
}

// acceptWeb opens a page's WebSocket. internal/web has checked its origin.
func acceptWeb(w http.ResponseWriter, r *http.Request) (*websocket.Conn, error) {
	c, err := websocket.Accept(w, r, nil)
	if err != nil {
		return nil, err
	}
	c.SetReadLimit(ipc.MaxLine)
	return c, nil
}

// webSocket serves a page's connection: many requests at once, each answered
// by its id, and event streams.
func (d *Daemon) webSocket(daemon context.Context) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		c, err := acceptWeb(w, r)
		if err != nil {
			return
		}
		defer c.CloseNow() //nolint:errcheck // it's over either way
		ctx, who, cancel := d.webContext(daemon, r)
		defer cancel()
		go d.webAlive(ctx, c, cancel)

		send := func(m ipc.WebMessage) error {
			b, err := json.Marshal(m)
			if err != nil {
				return err
			}
			wctx, done := context.WithTimeout(ctx, webWriteTimeout)
			defer done()
			if err := c.Write(wctx, websocket.MessageText, b); err != nil {
				cancel()
				return err
			}
			return nil
		}

		var running sync.WaitGroup
		defer running.Wait()
		defer cancel() // before waiting: its requests end with it
		slots := make(chan struct{}, webInFlight)
		hello := false
		for {
			_, b, err := c.Read(ctx)
			if err != nil {
				return
			}
			var req ipc.WebRequest
			if err := json.Unmarshal(b, &req); err != nil {
				_ = send(ipc.WebMessage{ID: req.ID, Error: "bad request: " + err.Error(), Code: ipc.CodeInvalid})
				continue
			}
			if req.Op == ipc.OpHello && !hello {
				// Answered before anything else runs, as those read who it is.
				hello = true
				h := helloOf(req.Data)
				defer d.hello(ctx, h, who)()
				d.clientVersion(h, helloVersion(req.Data))
				if send(webReply(req.ID, d.answer(ctx, req.Request))) != nil {
					return
				}
				continue
			}
			if req.Op == ipc.OpSubscribe {
				running.Go(func() { d.webEvents(ctx, req, send) })
				continue
			}
			select {
			case slots <- struct{}{}:
			case <-ctx.Done():
				return
			}
			running.Go(func() {
				defer func() { <-slots }()
				_ = send(webReply(req.ID, d.webAnswer(ctx, req.Request)))
			})
		}
	}
}

func webReply(id int64, r ipc.Response) ipc.WebMessage {
	return ipc.WebMessage{ID: id, OK: r.OK, Error: r.Error, Code: r.Code, Data: r.Data}
}

// webAnswer refuses what's only for acmd's own programs on the socket, and
// runs the rest.
func (d *Daemon) webAnswer(ctx context.Context, req ipc.Request) ipc.Response {
	switch req.Op {
	case ipc.OpShutdown, ipc.OpEvent:
		return ipc.Response{Error: req.Op + " isn't for the web UI", Code: errcode.Forbidden}
	}
	return d.answer(ctx, req)
}

// webEvents streams the daemon's events to a page's subscribe.
func (d *Daemon) webEvents(ctx context.Context, req ipc.WebRequest, send func(ipc.WebMessage) error) {
	var sr ipc.SubscribeRequest
	if len(req.Data) > 0 {
		var err error
		if sr, err = decode[ipc.SubscribeRequest](req.Data); err != nil {
			_ = send(ipc.WebMessage{ID: req.ID, Error: err.Error(), Code: ipc.CodeInvalid})
			return
		}
	}
	started := false
	err := d.stream(ctx, sr, func(ev ipc.Event) error {
		if !started {
			started = true
			if err := send(ipc.WebMessage{ID: req.ID, OK: true}); err != nil {
				return err
			}
		}
		return send(ipc.WebMessage{ID: req.ID, OK: true, Event: &ev})
	})
	if err != nil && !started {
		r := resultOf("", err)
		_ = send(ipc.WebMessage{ID: req.ID, Error: r.Error, Code: r.Code})
	}
}

// webAlive pings the page until it stops answering.
func (d *Daemon) webAlive(ctx context.Context, c *websocket.Conn, gone context.CancelFunc) {
	t := time.NewTicker(webPing)
	defer t.Stop()
	for {
		select {
		case <-ctx.Done():
			return
		case <-d.stop:
			gone()
			return
		case <-t.C:
			pctx, done := context.WithTimeout(ctx, webPing)
			err := c.Ping(pctx)
			done()
			if err != nil {
				gone()
				return
			}
		}
	}
}
