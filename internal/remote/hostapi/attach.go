package hostapi

import (
	"context"
	"net"
	"sync"
	"time"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/errcode"
	"github.com/brettmostert/agent-command/internal/remote/api"
	"github.com/brettmostert/agent-command/internal/remote/wire"
	"github.com/brettmostert/agent-command/internal/term"
)

// Attach relays a client's stream to the session's terminal byte for byte:
// after the OK reply, whatever the client writes goes to a fresh connection to
// the session's HostSocket, and whatever the terminal writes comes back. The
// host doesn't read term's frames; the client speaks term's protocol as a
// local pane does. See term.Relay for a client that falls behind.

var (
	// relayQueue is how much output may wait for a client.
	relayQueue = term.RelayQueue
	// dialTimeout bounds connecting to a session's terminal.
	dialTimeout = 2 * time.Second
)

func (a *API) attach(ctx context.Context, c *wire.Call, s *wire.Stream) error {
	var ref api.AttachRequest
	if err := c.Decode(&ref); err != nil {
		return err
	}
	if !term.HasMode(ref.Mode) {
		return wire.Errorf(errcode.NotSupported, "this host can't attach in %q mode: attach in %q", ref.Mode, term.ModeStream)
	}
	if err := a.attachable(ctx, ref.ID); err != nil {
		return err
	}
	conn, err := net.DialTimeout("unix", a.b.HostSocket(ref.ID), dialTimeout)
	if err != nil {
		return wire.Errorf(api.CodeNotRunning, "the session's terminal has ended: resume it on the host first")
	}
	r := term.NewRelay(s, conn, relayQueue)
	release := a.r.Attach(c.Conn, ref.ID, r)
	defer release()
	if err := s.OK(nil); err != nil {
		_ = r.Close()
		return nil
	}
	var watching sync.WaitGroup
	watching.Go(func() { a.watch(ctx, ref.ID, r) })
	r.Run()
	watching.Wait()
	return nil
}

// attachable says whether a paired device may attach to a session: any of
// this host's own that isn't archived (Direct Connect), not only Remote ones.
func (a *API) attachable(ctx context.Context, id string) error {
	st, err := a.b.State(ctx)
	if err != nil {
		return err
	}
	for _, s := range st.Sessions {
		if s.ID == id && s.Status != core.StatusArchived {
			return nil
		}
	}
	return notFound(id)
}

// watch ends the relay when the session can't be attached any more: archived
// or gone.
func (a *API) watch(ctx context.Context, id string, r *term.Relay) {
	for {
		_, next := a.b.Changes()
		if err := a.attachable(ctx, id); wire.IsCode(err, wire.CodeNotFound) {
			_ = r.Close()
			return
		}
		select {
		case <-next:
		case <-r.Done():
			return
		case <-ctx.Done():
			_ = r.Close()
			return
		}
	}
}
