package web

import (
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log"
	"net"
	"net/http"
	"strings"
	"sync/atomic"
	"testing"
	"testing/fstest"

	"github.com/brettmostert/agent-command/internal/config"
	"github.com/brettmostert/agent-command/internal/peer"
	"github.com/brettmostert/agent-command/internal/releasenotes"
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

type fixture struct {
	*Server
	cfg     atomic.Pointer[config.Web]
	changes atomic.Int32
	port    int
}

func (f *fixture) set(c config.Web) { f.cfg.Store(&c); f.Reload() }

func start(t *testing.T, opts ...func(*Options)) *fixture {
	t.Helper()
	f := &fixture{port: freePort(t)}
	f.cfg.Store(&config.Web{Enabled: true, Port: f.port})
	o := Options{
		Settings: func() config.Web { return *f.cfg.Load() },
		Sockets: map[string]http.HandlerFunc{"GET /ws": func(w http.ResponseWriter, r *http.Request) {
			fmt.Fprintf(w, "pid %d", PID(r.Context()))
		}},
		Log:      log.New(io.Discard, "", 0),
		OnChange: func() { f.changes.Add(1) },
	}
	for _, opt := range opts {
		opt(&o)
	}
	f.Server = New(o)
	f.Reload()
	t.Cleanup(f.Close)
	return f
}

type reply struct {
	code int
	h    http.Header
	body string
}

// get asks for path, naming host, with the headers given; no redirects.
func (f *fixture) get(t *testing.T, method, path, host string, headers ...string) reply {
	t.Helper()
	req, err := http.NewRequest(method, fmt.Sprintf("http://127.0.0.1:%d%s", f.port, path), nil)
	if err != nil {
		t.Fatal(err)
	}
	req.Host = host
	for i := 0; i+1 < len(headers); i += 2 {
		req.Header.Set(headers[i], headers[i+1])
	}
	c := &http.Client{Transport: &http.Transport{DisableKeepAlives: true},
		CheckRedirect: func(*http.Request, []*http.Request) error { return http.ErrUseLastResponse }}
	res, err := c.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer res.Body.Close()
	b, _ := io.ReadAll(res.Body)
	return reply{res.StatusCode, res.Header, string(b)}
}

func TestWhoGetsIn(t *testing.T) {
	f := start(t)
	here := fmt.Sprintf("localhost:%d", f.port)
	for _, c := range []struct {
		name, method, path, host string
		headers                  []string
		want                     int
	}{
		{"the page", "GET", "/", here, nil, 200},
		{"through a tunnel from another port", "GET", "/", "localhost:9000", nil, 200},
		{"a website's name pointed at this machine", "GET", "/", "evil.example:7434", nil, 403},
		{"a name that starts like localhost", "GET", "/", "localhost.evil.example", nil, 403},
		{"no host that parses", "GET", "/", "[", nil, 403},
		{"by address", "GET", "/a?b=c", fmt.Sprintf("127.0.0.1:%d", f.port), nil, 307},
		{"by IPv6 address", "GET", "/", "[::1]:7434", nil, 307},
		{"a change by address", "POST", "/", "127.0.0.1", nil, 403},
		{"a change to the page", "POST", "/", here, nil, 405},
		{"the page's own WebSocket", "GET", "/ws", here, []string{"Origin", "http://" + here}, 200},
		{"its WebSocket through a tunnel", "GET", "/ws", "localhost:9000", []string{"Origin", "http://localhost:9000"}, 200},
		{"a website's WebSocket", "GET", "/ws", here, []string{"Origin", "https://evil.example"}, 403},
		{"another local server's page", "GET", "/ws", here, []string{"Origin", "http://localhost:3000"}, 403},
		{"a WebSocket that says no origin", "GET", "/ws", here, nil, 403},
	} {
		if res := f.get(t, c.method, c.path, c.host, c.headers...); res.code != c.want {
			t.Errorf("%s: %d (%s), want %d", c.name, res.code, strings.TrimSpace(res.body), c.want)
		}
	}
	res := f.get(t, "GET", "/a?b=c", fmt.Sprintf("127.0.0.1:%d", f.port))
	if got := res.h.Get("Location"); got != fmt.Sprintf("http://localhost:%d/a?b=c", f.port) {
		t.Errorf("redirected to %q", got)
	}
}

func TestItServesTheReleaseNotes(t *testing.T) {
	f := start(t)
	res := f.get(t, "GET", "/release-notes.json", fmt.Sprintf("localhost:%d", f.port))
	var all []releasenotes.Release
	if err := json.Unmarshal([]byte(res.body), &all); err != nil || res.code != 200 {
		t.Fatalf("%d, %v: %.80s", res.code, err, res.body)
	}
	if len(all) == 0 || all[0].Version == "" || len(all[0].Changes) == 0 {
		t.Errorf("the newest release has no version or changes: %+v", all[:min(1, len(all))])
	}
}

func TestAnotherUsersConnectionIsRefused(t *testing.T) {
	var asked atomic.Int32
	refuse := func(net.Conn) (int, error) { asked.Add(1); return 0, peer.ErrUnknown }
	f := start(t, func(o *Options) { o.Owner = refuse })
	here := fmt.Sprintf("localhost:%d", f.port)
	for _, path := range []string{"/", "/ws", "/assets/x.js"} {
		res := f.get(t, "GET", path, here, "Origin", "http://"+here)
		if res.code != http.StatusForbidden || !strings.Contains(res.body, "isn't from a program of yours") {
			t.Errorf("%s: %d %s", path, res.code, res.body)
		}
	}
	if asked.Load() != 3 {
		t.Errorf("looked up %d owners for 3 connections", asked.Load())
	}
}

func TestOwnerIsLookedUpOncePerConnection(t *testing.T) {
	var asked atomic.Int32
	f := start(t, func(o *Options) {
		o.Owner = func(net.Conn) (int, error) { asked.Add(1); return 42, nil }
	})
	c := &http.Client{Transport: &http.Transport{}}
	defer c.CloseIdleConnections()
	for range 3 {
		res, err := c.Get(f.Status().URL)
		if err != nil {
			t.Fatal(err)
		}
		_, _ = io.Copy(io.Discard, res.Body)
		_ = res.Body.Close()
	}
	if asked.Load() != 1 {
		t.Errorf("looked up the owner %d times for one connection", asked.Load())
	}
	here := fmt.Sprintf("localhost:%d", f.port)
	if res := f.get(t, "GET", "/ws", here, "Origin", "http://"+here); res.body != "pid 42" {
		t.Errorf("the caller is %q", res.body)
	}
}

func TestPolicyHeaders(t *testing.T) {
	f := start(t)
	res := f.get(t, "GET", "/", fmt.Sprintf("localhost:%d", f.port))
	csp := res.h.Get("Content-Security-Policy")
	for _, want := range []string{"default-src 'none'", "script-src 'self';", "frame-ancestors 'none'", "connect-src 'self'"} {
		if !strings.Contains(csp, want) {
			t.Errorf("no %s in %s", want, csp)
		}
	}
	if res.h.Get("X-Frame-Options") != "DENY" || res.h.Get("X-Content-Type-Options") != "nosniff" || res.h.Get("Cache-Control") != "no-store" {
		t.Errorf("headers: %v", res.h)
	}
}

// Stopped as soon as it started, it has let its port go: nothing waits for the
// server to begin listening first.
func TestLeavesItsPortAtOnce(t *testing.T) {
	f := start(t)
	for range 200 {
		f.set(config.Web{Enabled: true, Port: f.port})
		f.set(config.Web{Port: f.port})
		ln, err := net.Listen("tcp", fmt.Sprintf("127.0.0.1:%d", f.port))
		if err != nil {
			t.Fatalf("still on its port: %v", err)
		}
		_ = ln.Close()
	}
}

func TestFollowsItsSettings(t *testing.T) {
	f := start(t)
	if st := f.Status(); !st.Listening || st.Port != f.port || st.URL != fmt.Sprintf("http://localhost:%d", f.port) {
		t.Fatalf("status = %+v", st)
	}
	was := f.changes.Load()
	f.Reload()
	if f.changes.Load() != was {
		t.Error("said it changed when nothing did")
	}

	next := freePort(t)
	f.set(config.Web{Enabled: true, Port: next})
	if st := f.Status(); !st.Listening || st.Port != next {
		t.Errorf("after moving: %+v", st)
	}
	if c, err := net.Dial("tcp", fmt.Sprintf("127.0.0.1:%d", f.port)); err == nil {
		_ = c.Close()
		t.Error("still on the old port")
	}

	// A port that's taken: it says so, and starts once it's free.
	taken, err := net.Listen("tcp", "127.0.0.1:0")
	if err != nil {
		t.Fatal(err)
	}
	port := taken.Addr().(*net.TCPAddr).Port
	f.set(config.Web{Enabled: true, Port: port})
	if st := f.Status(); st.Listening || st.URL != "" || !strings.Contains(st.Error, "is taken by another program") {
		t.Errorf("on a taken port: %+v", st)
	}
	_ = taken.Close()
	f.Reload()
	if st := f.Status(); !st.Listening || st.Error != "" {
		t.Errorf("once it's free: %+v", st)
	}

	f.set(config.Web{Port: port})
	if st := f.Status(); st.Enabled || st.Listening || st.Error != "" {
		t.Errorf("off: %+v", st)
	}
	f.Close()
	f.set(config.Web{Enabled: true, Port: port})
	if f.Status().Listening {
		t.Error("started after it was closed")
	}
	(*Server)(nil).Close() // a daemon that stops before it starts one
}

// A port free on 127.0.0.1 but taken on ::1 is taken: a browser may go to
// either for localhost.
func TestPortTakenOnIPv6Only(t *testing.T) {
	ln, err := net.Listen("tcp6", "[::1]:0")
	if err != nil {
		t.Skip("no IPv6 here")
	}
	defer ln.Close()
	if lns, err := listen(ln.Addr().(*net.TCPAddr).Port); err == nil {
		for _, l := range lns {
			_ = l.Close()
		}
		t.Error("listened on a port another program has on ::1")
	}
	if err := listenError(1, errors.New("other")); err.Error() != "other" {
		t.Errorf("another error: %v", err)
	}
}

func TestServesFiles(t *testing.T) {
	h := serveFiles(fstest.MapFS{
		"index.html":        {Data: []byte("the page")},
		"assets/app-1.js":   {Data: []byte("js")},
		"icon.svg":          {Data: []byte("<svg/>")},
		".keep":             {Data: nil},
		"assets/sub/a.font": {Data: []byte("f")},
	})
	get := func(path string) (int, string, http.Header) {
		w := &recorder{h: http.Header{}, code: 200}
		r, _ := http.NewRequest("GET", path, nil)
		h.ServeHTTP(w, r)
		return w.code, w.b.String(), w.h
	}
	for _, c := range []struct {
		path, body, cache string
		code              int
	}{
		{"/", "the page", "no-store", 200},
		{"/index.html", "the page", "no-store", 200},
		{"/session/abc", "the page", "no-store", 200},
		{"/assets/app-1.js", "js", "immutable", 200},
		{"/icon.svg", "<svg/>", "no-cache", 200},
		{"/.keep", "the page", "no-store", 200},
		{"/assets/gone.js", "404", "", 404},
		{"/assets", "the page", "no-store", 200},
	} {
		code, body, hd := get(c.path)
		if code != c.code || !strings.Contains(body, c.body) || !strings.Contains(hd.Get("Cache-Control"), c.cache) {
			t.Errorf("%s: %d %q, cache %q", c.path, code, body, hd.Get("Cache-Control"))
		}
	}
	// A build with no page says so.
	h = serveFiles(fstest.MapFS{".keep": {}})
	if _, body, _ := get("/"); !strings.Contains(body, "built without its web UI") {
		t.Errorf("no page: %s", body)
	}
}

type recorder struct {
	h    http.Header
	code int
	b    strings.Builder
}

func (r *recorder) Header() http.Header         { return r.h }
func (r *recorder) WriteHeader(code int)        { r.code = code }
func (r *recorder) Write(b []byte) (int, error) { return r.b.Write(b) }
