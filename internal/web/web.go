// Package web serves the web UI on localhost: the page's files, and the
// WebSockets its page uses the daemon with. There's no sign-in, so every
// connection is checked instead: the program on the other end must belong to
// the user acmd runs as, the request must name localhost, and a WebSocket
// must come from the page itself, not from another website.
package web

import (
	"context"
	"errors"
	"fmt"
	"log"
	"net"
	"net/http"
	"net/url"
	"strconv"
	"sync"
	"syscall"
	"time"

	"github.com/brettmostert/agent-command/internal/config"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/peer"
)

// Options are what the server needs of the daemon.
type Options struct {
	// Settings are [web] in config.toml, as they are now.
	Settings func() config.Web
	// Sockets are the WebSocket handlers, by path pattern (http.ServeMux's).
	// The caller's pid is PID(r.Context()), 0 when it isn't known.
	Sockets map[string]http.HandlerFunc
	// Owner finds the process on the other end of a connection, and refuses
	// one that isn't the user's (default: peer.Loopback).
	Owner func(net.Conn) (int, error)
	Log   *log.Logger
	// OnChange is called when the status may have changed.
	OnChange func()
}

// Server is the web UI's listener. It follows its settings: Reload applies
// them.
type Server struct {
	o  Options
	mu sync.Mutex
	// at are the settings it was last started with.
	at     config.Web
	srv    *http.Server
	lns    []net.Listener // srv's
	err    error
	closed bool
	cancel context.CancelFunc // ends its WebSockets
	open   sync.WaitGroup     // requests being served
}

// New makes a server: Reload starts it, when it's on.
func New(o Options) *Server {
	if o.Owner == nil {
		o.Owner = peer.Loopback
	}
	if o.OnChange == nil {
		o.OnChange = func() {}
	}
	return &Server{o: o}
}

// Reload applies the settings: it starts, stops, or moves to another port.
// One that couldn't listen tries again.
func (s *Server) Reload() {
	want := s.o.Settings()
	s.mu.Lock()
	if s.closed || (want == s.at && (s.srv != nil) == want.Enabled) {
		s.mu.Unlock()
		return
	}
	s.stopLocked()
	was := s.err
	s.at, s.err = want, nil
	if want.Enabled {
		if s.err = s.startLocked(want.Port); s.err != nil {
			// Reload comes with every change of settings: say it once.
			if was == nil || was.Error() != s.err.Error() {
				s.o.Log.Printf("web: %v", s.err)
			}
		} else {
			s.o.Log.Printf("web: listening on %s", address(want.Port))
		}
	}
	s.mu.Unlock()
	s.o.OnChange()
}

// Close stops it for good, and waits for what it serves to end.
func (s *Server) Close() {
	if s == nil {
		return
	}
	s.mu.Lock()
	s.closed = true
	s.stopLocked()
	s.mu.Unlock()
	s.open.Wait()
}

// track counts next's requests, so Close waits for them. One that comes as
// the server stops is turned away.
func (s *Server) track(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		s.mu.Lock()
		if s.closed {
			s.mu.Unlock()
			http.Error(w, "stopping", http.StatusServiceUnavailable)
			return
		}
		s.open.Add(1)
		s.mu.Unlock()
		defer s.open.Done()
		next.ServeHTTP(w, r)
	})
}

// Status is how it stands.
func (s *Server) Status() ipc.WebStatus {
	s.mu.Lock()
	defer s.mu.Unlock()
	st := ipc.WebStatus{Enabled: s.at.Enabled, Listening: s.srv != nil, Port: s.at.Port}
	if s.srv != nil {
		st.URL = address(s.at.Port)
	}
	if s.err != nil {
		st.Error = s.err.Error()
	}
	return st
}

func address(port int) string { return "http://localhost:" + strconv.Itoa(port) }

func (s *Server) stopLocked() {
	if s.srv == nil {
		return
	}
	s.cancel() // http.Server doesn't end WebSockets: they're hijacked
	_ = s.srv.Close()
	// It closes only those it has begun to serve, which a server stopped as it
	// starts may not have.
	for _, ln := range s.lns {
		_ = ln.Close()
	}
	s.srv, s.lns = nil, nil
}

func (s *Server) startLocked(port int) error {
	lns, err := listen(port)
	if err != nil {
		return err
	}
	ctx, cancel := context.WithCancel(context.Background())
	srv := &http.Server{
		Handler:           s.handler(),
		ReadHeaderTimeout: 10 * time.Second,
		IdleTimeout:       2 * time.Minute,
		MaxHeaderBytes:    64 << 10,
		ErrorLog:          s.o.Log,
		BaseContext:       func(net.Listener) context.Context { return ctx },
		ConnContext: func(ctx context.Context, c net.Conn) context.Context {
			return context.WithValue(ctx, connKey{}, &conn{c: c, owner: s.o.Owner})
		},
	}
	s.srv, s.lns, s.cancel = srv, lns, cancel
	for _, ln := range lns {
		go func() { _ = srv.Serve(ln) }()
	}
	return nil
}

// listen opens port on 127.0.0.1 and ::1, as a browser may use either for
// localhost. Both or none: whatever else has the port on the other one would
// get the browser's connections.
func listen(port int) ([]net.Listener, error) {
	v4, err := net.Listen("tcp4", net.JoinHostPort("127.0.0.1", strconv.Itoa(port)))
	if err != nil {
		return nil, listenError(port, err)
	}
	v6, err := net.Listen("tcp6", net.JoinHostPort("::1", strconv.Itoa(port)))
	if err == nil {
		return []net.Listener{v4, v6}, nil
	}
	if taken(err) {
		_ = v4.Close()
		return nil, listenError(port, err)
	}
	return []net.Listener{v4}, nil // no IPv6 here
}

func listenError(port int, err error) error {
	if taken(err) {
		return fmt.Errorf("port %d is taken by another program", port)
	}
	return err
}

// taken says whether err is a port in use: WSAEADDRINUSE on Windows.
func taken(err error) bool {
	return errors.Is(err, syscall.EADDRINUSE) || errors.Is(err, syscall.Errno(10048))
}

// conn is a connection, whose owner is looked up once, for its first request.
type conn struct {
	c     net.Conn
	owner func(net.Conn) (int, error)
	once  sync.Once
	pid   int
	err   error
}

type connKey struct{}

func (c *conn) check() error {
	c.once.Do(func() { c.pid, c.err = c.owner(c.c) })
	return c.err
}

// PID is the process that made a request's connection, 0 when it isn't known.
func PID(ctx context.Context) int {
	if c, ok := ctx.Value(connKey{}).(*conn); ok && c.check() == nil {
		return c.pid
	}
	return 0
}

// policy is the page's Content-Security-Policy: nothing from anywhere else,
// and no other page may frame it. Styles are the one thing allowed inline:
// the terminal sets its colors and sizes that way.
const policy = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; " +
	"font-src 'self' data:; connect-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"

func (s *Server) handler() http.Handler {
	mux := http.NewServeMux()
	for path, h := range s.o.Sockets {
		mux.HandleFunc(path, sameOrigin(h))
	}
	mux.HandleFunc("GET /release-notes.json", releaseNotes)
	mux.Handle("/", files())
	return s.track(s.guard(mux))
}

// guard lets in only the user's own programs, asking for localhost.
func (s *Server) guard(next http.Handler) http.Handler {
	return http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		h := w.Header()
		h.Set("Content-Security-Policy", policy)
		h.Set("X-Content-Type-Options", "nosniff")
		h.Set("X-Frame-Options", "DENY")
		h.Set("Referrer-Policy", "no-referrer")
		h.Set("Cross-Origin-Opener-Policy", "same-origin")
		h.Set("Cross-Origin-Resource-Policy", "same-origin")
		c, ok := r.Context().Value(connKey{}).(*conn)
		if !ok {
			http.Error(w, "refused", http.StatusForbidden)
			return
		}
		if err := c.check(); err != nil {
			s.o.Log.Printf("web: refused a connection: %v", err)
			http.Error(w, "Refused: "+err.Error()+".", http.StatusForbidden)
			return
		}
		// A website can point its own name at 127.0.0.1 (DNS rebinding), but
		// its requests still name it.
		u, err := url.Parse("http://" + r.Host)
		if err != nil {
			http.Error(w, "refused", http.StatusForbidden)
			return
		}
		switch u.Hostname() {
		case "localhost":
		case "127.0.0.1", "::1":
			// One address, so the browser keeps one set of saved state.
			to := "localhost"
			if p := u.Port(); p != "" {
				to = net.JoinHostPort(to, p)
			}
			if r.Method == http.MethodGet || r.Method == http.MethodHead {
				w.Header().Set("Location", "http://"+to+r.URL.RequestURI())
				w.WriteHeader(http.StatusTemporaryRedirect)
				return
			}
			http.Error(w, "Refused: use "+to+".", http.StatusForbidden)
			return
		default:
			s.o.Log.Printf("web: refused a request for another host, %q", r.Host)
			http.Error(w, "Refused: the web UI is only at localhost.", http.StatusForbidden)
			return
		}
		next.ServeHTTP(w, r)
	})
}

// sameOrigin lets in only a request from the page itself: browsers let any
// website open a WebSocket to localhost, and say which one it is. The port is
// the one the browser uses, so it works over an SSH tunnel from another port.
func sameOrigin(next http.HandlerFunc) http.HandlerFunc {
	return func(w http.ResponseWriter, r *http.Request) {
		if r.Header.Get("Origin") != "http://"+r.Host {
			http.Error(w, "Refused: this isn't from the web UI's own page.", http.StatusForbidden)
			return
		}
		next(w, r)
	}
}
