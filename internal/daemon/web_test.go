package daemon

import (
	"context"
	"encoding/json"
	"net"
	"net/http"
	"path/filepath"
	"reflect"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/coder/websocket"
	"github.com/coder/websocket/wsjson"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/paths"
	"github.com/brettmostert/agent-command/internal/proc"
)

func freePort(t *testing.T) int {
	t.Helper()
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer ln.Close()
	return ln.Addr().(*net.TCPAddr).Port
}

// webDaemon starts a daemon with the web UI on, and returns its address.
func webDaemon(t *testing.T, p paths.Paths, opts ...func(*Config)) (*running, string) {
	t.Helper()
	p.ConfigDir = filepath.Join(filepath.Dir(p.StateDir), "c")
	port := freePort(t)
	for k, v := range map[string]any{"enabled": true, "port": port} {
		if err := writeSetting(p.Config(), "web", k, v); err != nil {
			t.Fatal(err)
		}
	}
	r := start(t, p, append([]func(*Config){func(c *Config) { c.Paths = p; c.ConfigFile = p.Config(); c.ReconcileEvery = 20 * time.Millisecond }}, opts...)...)
	return r, "localhost:" + strconv.Itoa(port)
}

// page is a web UI page's connection.
type page struct {
	t    *testing.T
	c    *websocket.Conn
	next int64
	// events are what came for a subscribe while a reply was waited for.
	events []ipc.Event
}

func openPage(t *testing.T, at string) *page {
	t.Helper()
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	c, res, err := websocket.Dial(ctx, "ws://"+at+"/ws", &websocket.DialOptions{HTTPHeader: http.Header{"Origin": {"http://" + at}}})
	if err != nil {
		t.Fatal(err)
	}
	if res.Body != nil {
		_ = res.Body.Close()
	}
	c.SetReadLimit(-1)
	t.Cleanup(func() { _ = c.CloseNow() })
	return &page{t: t, c: c}
}

func (p *page) read() ipc.WebMessage {
	p.t.Helper()
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	var m ipc.WebMessage
	if err := wsjson.Read(ctx, p.c, &m); err != nil {
		p.t.Fatal(err)
	}
	return m
}

func (p *page) send(op string, in any) int64 {
	p.t.Helper()
	p.next++
	req := ipc.WebRequest{ID: p.next, Request: ipc.Request{Op: op}}
	if in != nil {
		req.Data, _ = json.Marshal(in)
	}
	if err := wsjson.Write(context.Background(), p.c, req); err != nil {
		p.t.Fatal(err)
	}
	return p.next
}

func (p *page) call(op string, in any) ipc.WebMessage {
	p.t.Helper()
	id := p.send(op, in)
	for {
		m := p.read()
		if m.Event != nil {
			p.events = append(p.events, *m.Event)
			continue
		}
		if m.ID == id {
			return m
		}
	}
}

func (p *page) event(want func(ipc.Event) bool) ipc.Event {
	p.t.Helper()
	for {
		for i, ev := range p.events {
			if want(ev) {
				p.events = p.events[i+1:]
				return ev
			}
		}
		p.events = nil
		if m := p.read(); m.Event != nil {
			p.events = []ipc.Event{*m.Event}
		}
	}
}

func TestWebAnswersAsTheSocketDoes(t *testing.T) {
	p := testPaths(t)
	seedHosted(t, p, "c1")
	_, at := webDaemon(t, p)
	sock, pg := dial(t, p), openPage(t, at)
	if m := pg.call(ipc.OpHello, ipc.Hello{Proto: ipc.Proto, Version: testVersion,
		Client: &ipc.ClientHello{ID: "web-1", Kind: ipc.KindWeb, Device: "Chrome"}}); !m.OK {
		t.Fatalf("hello: %+v", m)
	}

	for _, c := range []struct {
		op string
		in any
	}{
		{ipc.OpHarnesses, nil},
		{ipc.OpConfigGet, nil},
		{ipc.OpWebStatus, nil},
		{ipc.OpSessionList, ipc.SessionListRequest{}},
		{ipc.OpSessionScreen, ipc.ScreenRequest{}},
		{"nope", nil},
		{ipc.OpMutate, "x"},
	} {
		var want json.RawMessage
		err := sock.Call(c.op, c.in, &want)
		m := pg.call(c.op, c.in)
		if m.OK != (err == nil) {
			t.Errorf("%s: ok %v on the page, %v on the socket", c.op, m.OK, err)
			continue
		}
		if err != nil {
			if m.Code == "" || !strings.Contains(err.Error(), m.Error) {
				t.Errorf("%s: %q (%s) on the page, %v on the socket", c.op, m.Error, m.Code, err)
			}
			continue
		}
		var a, b any
		_ = json.Unmarshal(want, &a)
		_ = json.Unmarshal(m.Data, &b)
		if !reflect.DeepEqual(a, b) {
			t.Errorf("%s: %s on the page, %s on the socket", c.op, m.Data, want)
		}
	}

	// It's a client like the apps.
	var clients []ipc.Client
	if err := sock.Call(ipc.OpClients, nil, &clients); err != nil || len(clients) != 1 || clients[0].Kind != ipc.KindWeb || !clients[0].Connected {
		t.Errorf("clients = %+v, %v", clients, err)
	}
	// What's only for acmd's own programs.
	for _, op := range []string{ipc.OpShutdown, ipc.OpEvent} {
		if m := pg.call(op, nil); m.OK || m.Code != "forbidden" {
			t.Errorf("%s: %+v", op, m)
		}
	}
	if m := pg.call(ipc.OpPing, nil); !m.OK {
		t.Errorf("ping after the refusals: %+v", m)
	}
}

func TestWebStreamsEvents(t *testing.T) {
	p := testPaths(t)
	seedHosted(t, p, "c1")
	_, at := webDaemon(t, p)
	pg := openPage(t, at)
	if m := pg.call(ipc.OpSubscribe, ipc.SubscribeRequest{Types: []string{"nope"}}); m.OK || m.Code != ipc.CodeInvalid {
		t.Errorf("a type that isn't one: %+v", m)
	}
	if m := pg.call(ipc.OpSubscribe, "x"); m.OK {
		t.Errorf("bad data: %+v", m)
	}
	if m := pg.call(ipc.OpSubscribe, nil); !m.OK {
		t.Fatalf("subscribe: %+v", m)
	}
	first := pg.event(func(ev ipc.Event) bool { return ev.Type == ipc.EventSnapshot })
	if first.Snapshot == nil || len(first.Snapshot.Sessions) != 1 || first.Snapshot.Web == nil || !first.Snapshot.Web.Listening {
		t.Fatalf("snapshot = %+v", first.Snapshot)
	}
	id := first.Snapshot.Sessions[0].ID

	// Requests still work beside the stream, and their changes come on it.
	if m := pg.call(ipc.OpMutate, ipc.Mutation{Kind: ipc.MutRename, Targets: ipc.Here(id), Text: "from the page"}); !m.OK {
		t.Fatalf("rename: %+v", m)
	}
	ev := pg.event(func(ev ipc.Event) bool { return ev.Entity == ipc.EntitySession })
	var s ipc.Session
	if err := json.Unmarshal(ev.Data, &s); err != nil || s.Name != "from the page" {
		t.Errorf("event = %+v", ev)
	}

	// A page that comes back gets what it missed, not everything.
	pg.call(ipc.OpMutate, ipc.Mutation{Kind: ipc.MutRename, Targets: ipc.Here(id), Text: "while it was away"})
	pg.event(func(ev ipc.Event) bool { return strings.Contains(string(ev.Data), "while it was away") })
	back := openPage(t, at)
	back.call(ipc.OpSubscribe, ipc.SubscribeRequest{Since: ev.Rev})
	if ev := back.event(func(ipc.Event) bool { return true }); ev.Type != ipc.EventUpdated || ev.ID != id {
		t.Errorf("resumed with %+v", ev)
	}
}

// An agent that opens the page's connection itself still can't answer a
// permission prompt: the caller is the program that connected.
func TestWebCallerIsTheProgramThatConnected(t *testing.T) {
	p := testPaths(t)
	id := seedSession(t, p, &core.Session{Status: core.StatusStarting})
	_, at := webDaemon(t, p, func(c *Config) {
		c.WebOwner = func(net.Conn) (int, error) { return 77, nil }
		c.ProcInfo = func(pid int) (proc.Proc, error) {
			if pid == 77 {
				return proc.Proc{Pid: 77, PPid: 1, Comm: "claude"}, nil
			}
			return proc.Proc{}, context.Canceled
		}
	})
	c := dial(t, p)
	must(t, c.Call(ipc.OpEvent, hookEvent("PermissionRequest", `{"session_id":"c1","tool_name":"Bash","tool_input":{"command":"ls"}}`,
		time.Now(), ipc.HookContext{HostSession: id}), nil))
	items := snapshot(t, c).Inbox
	if len(items) != 1 {
		t.Fatalf("inbox = %+v", items)
	}
	pg := openPage(t, at)
	if m := pg.call(ipc.OpInboxAnswer, ipc.InboxAnswer{ID: items[0].ID, Option: 1}); m.OK || m.Code != "forbidden" {
		t.Errorf("an agent's answer: %+v", m)
	}
}

func TestWebPortTakenIsAWarning(t *testing.T) {
	p := testPaths(t)
	taken, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	defer taken.Close()
	webDaemon(t, p)
	c := dial(t, p)
	port := taken.Addr().(*net.TCPAddr).Port
	if err := c.Call(ipc.OpConfigSet, ipc.ConfigSet{Values: map[string]any{"web.port": port}}, nil); err != nil {
		t.Fatal(err)
	}
	var snap ipc.Snapshot
	if err := c.Call(ipc.OpSnapshot, nil, &snap); err != nil {
		t.Fatal(err)
	}
	found := false
	for _, h := range snap.Health {
		found = found || h.ID == ipc.HealthWebPort && strings.Contains(h.Detail, strconv.Itoa(port))
	}
	if !found || snap.Web.Listening || snap.Web.Error == "" {
		t.Errorf("health = %+v, web = %+v", snap.Health, snap.Web)
	}
}

// The daemon stops with a page open, and a page is cut off when the web UI
// is turned off.
func TestWebClosesItsPages(t *testing.T) {
	p := testPaths(t)
	r, at := webDaemon(t, p)
	closed := func(pg *page) {
		t.Helper()
		ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
		defer cancel()
		for {
			if _, _, err := pg.c.Read(ctx); err != nil {
				if ctx.Err() != nil {
					t.Error("the page's connection stayed open")
				}
				return
			}
		}
	}
	c := dial(t, p)
	set := func(on bool) {
		t.Helper()
		if err := c.Call(ipc.OpConfigSet, ipc.ConfigSet{Values: map[string]any{"web.enabled": on}}, nil); err != nil {
			t.Fatal(err)
		}
	}
	pg := openPage(t, at)
	pg.call(ipc.OpSubscribe, nil)
	set(false)
	closed(pg)
	set(true)
	pg = openPage(t, at)
	pg.call(ipc.OpSubscribe, nil)
	r.cancel()
	closed(pg)
	select {
	case <-r.Done:
	case <-time.After(5 * time.Second):
		t.Error("the daemon didn't stop")
	}
}
