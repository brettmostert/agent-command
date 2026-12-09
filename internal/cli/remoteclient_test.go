package cli

import (
	"bufio"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"net"
	"os"
	"path/filepath"
	"runtime"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/spf13/cobra"

	"github.com/brettmostert/agent-command/internal/core"
	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/paths"
	"github.com/brettmostert/agent-command/internal/remote/api"
	"github.com/brettmostert/agent-command/internal/remote/identity"
	"github.com/brettmostert/agent-command/internal/version"
)

// fakeDaemon answers ipc ops on the daemon's socket with handlers, and
// records what it was asked.
type fakeDaemon struct {
	t     *testing.T
	p     paths.Paths
	mu    sync.Mutex
	ops   map[string]func(json.RawMessage) (any, error)
	calls []string // "op data"
}

func newFakeDaemon(t *testing.T) *fakeDaemon {
	t.Helper()
	dir, err := os.MkdirTemp("", "acmdf") // short: sockets have a length limit
	must(t, err)
	t.Cleanup(func() { os.RemoveAll(dir) })
	p := paths.Paths{StateDir: filepath.Join(dir, "s"), RuntimeDir: filepath.Join(dir, "r"), ConfigDir: filepath.Join(dir, "c")}
	t.Setenv("ACMD_STATE_DIR", p.StateDir)
	t.Setenv("ACMD_RUNTIME_DIR", p.RuntimeDir)
	t.Setenv("ACMD_CONFIG_DIR", p.ConfigDir)
	t.Setenv("ACMD_NO_AUTO_INIT", "1")
	orig := spawnDaemon
	spawnDaemon = func(paths.Paths) error { return errors.New("tests start the daemon themselves") }
	t.Cleanup(func() { spawnDaemon = orig })
	must(t, os.MkdirAll(p.RuntimeDir, 0o700))
	ln, err := net.Listen("unix", p.Socket())
	must(t, err)
	t.Cleanup(func() { ln.Close() })
	f := &fakeDaemon{t: t, p: p, ops: map[string]func(json.RawMessage) (any, error){}}
	f.handle(ipc.OpHello, func(json.RawMessage) (any, error) {
		return ipc.Hello{Proto: ipc.Proto, Version: version.Get().Version}, nil
	})
	go func() {
		for {
			c, err := ln.Accept()
			if err != nil {
				return
			}
			go f.serve(c)
		}
	}()
	return f
}

func (f *fakeDaemon) handle(op string, fn func(json.RawMessage) (any, error)) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.ops[op] = fn
}

// reply answers op with v always.
func (f *fakeDaemon) reply(op string, v any) {
	f.handle(op, func(json.RawMessage) (any, error) { return v, nil })
}

func (f *fakeDaemon) fail(op, msg string) {
	f.handle(op, func(json.RawMessage) (any, error) { return nil, errors.New(msg) })
}

func (f *fakeDaemon) serve(c net.Conn) {
	defer c.Close()
	r := bufio.NewReader(c)
	for {
		var req ipc.Request
		if ipc.ReadJSON(r, &req) != nil {
			return
		}
		f.mu.Lock()
		fn := f.ops[req.Op]
		if req.Op != ipc.OpHello {
			f.calls = append(f.calls, strings.TrimSpace(req.Op+" "+string(req.Data)))
		}
		f.mu.Unlock()
		resp := ipc.Response{OK: true}
		if fn == nil {
			resp = ipc.Response{Error: "unknown op " + req.Op}
		} else if v, err := fn(req.Data); err != nil {
			resp = ipc.Response{Error: err.Error()}
			var re *ipc.RemoteError
			if errors.As(err, &re) {
				resp.Error, resp.Code = re.Msg, re.Code
			}
		} else if v != nil {
			b, _ := json.Marshal(v)
			resp.Data = b
		}
		if ipc.WriteJSON(c, resp) != nil {
			return
		}
	}
}

func (f *fakeDaemon) called() []string {
	f.mu.Lock()
	defer f.mu.Unlock()
	return append([]string(nil), f.calls...)
}

// calledWith says whether op was called with data containing each of want.
func (f *fakeDaemon) calledWith(op string, want ...string) bool {
	for _, c := range f.called() {
		if c != op && !strings.HasPrefix(c, op+" ") {
			continue
		}
		ok := true
		for _, w := range want {
			ok = ok && strings.Contains(c, w)
		}
		if ok {
			return true
		}
	}
	return false
}

func errContains(t *testing.T, err error, want string) {
	t.Helper()
	if err == nil || !strings.Contains(err.Error(), want) {
		t.Errorf("error %v, want one with %q", err, want)
	}
}

// sampleSessions are a host's sessions, as browse lists them.
var sampleSessions = []*core.Session{
	{ID: "r1", Name: "auth", HarnessKind: "claude", Cwd: "/w/api", Status: core.StatusBusy, Unseen: true, Host: "studio", Kind: core.KindHosted},
	{ID: "r2", Name: "docs", HarnessKind: "terminal", Cwd: "/w/docs", Status: core.StatusWaiting, Host: "studio", Kind: core.KindHosted},
	{ID: "r3", Name: "docs-site", HarnessKind: "claude", Cwd: "/w/site", Status: core.StatusDone, Host: "studio", Kind: core.KindHosted},
	{ID: "r4", HarnessKind: "claude", Cwd: "/w/x", Status: core.StatusDone, Host: "studio", Kind: core.KindHosted},
}

var sampleBrowse = ipc.RemoteBrowse{Host: "studio", Sessions: ipc.SessionsOf(sampleSessions)}

func TestResolveRemoteSession(t *testing.T) {
	if s, err := resolveRemoteSession("studio", sampleSessions, " r2 "); err != nil || s.ID != "r2" {
		t.Errorf("r2: %v, %v", s, err)
	}
	// Only an id: never a number, a name or a prefix.
	for _, sel := range []string{"1", "#3", "AUTH", "docs", "au", "r", " "} {
		_, err := resolveRemoteSession("studio", sampleSessions, sel)
		errContains(t, err, "studio has no session")
		errContains(t, err, "give its id (see acmd remote browse studio)")
	}
}

func TestHostProblemsAndExitCodes(t *testing.T) {
	for _, tc := range []struct {
		h    ipc.RemoteHost
		code int
		msg  string
	}{
		{ipc.RemoteHost{Name: "a", Address: "a:1", State: ipc.HostUnreachable, Error: "connection refused"}, 3, "a (a:1) can't be reached: connection refused"},
		{ipc.RemoteHost{Name: "a", Address: "a:1", State: ipc.HostConnecting}, 3, "a (a:1) can't be reached"},
		{ipc.RemoteHost{Name: "a", State: ipc.HostPending, OurFingerprint: "SHA256:me"}, 4, "waiting for approval: on a, approve this machine with acmd remote requests (your fingerprint is SHA256:me)"},
		{ipc.RemoteHost{Name: "a", State: ipc.HostUnauthorized, OurFingerprint: "SHA256:me"}, 5, "on a, run acmd remote authorize SHA256:me"},
		{ipc.RemoteHost{Name: "a", State: ipc.HostFingerprint, Fingerprint: "SHA256:p", Seen: "SHA256:s"}, 6, "it shows SHA256:s, but you pinned SHA256:p. If its identity changed on purpose, run acmd remote edit a --fingerprint SHA256:s"},
		{ipc.RemoteHost{Name: "a", State: ipc.HostVersion, Error: "api 2"}, 7, "a speaks another protocol version: api 2"},
		{ipc.RemoteHost{Name: "a", State: ipc.HostVersion}, 7, "update acmd on both machines"},
	} {
		err := hostProblem(tc.h)
		if ExitCode(err) != tc.code {
			t.Errorf("%s: code %d, want %d", tc.h.State, ExitCode(err), tc.code)
		}
		errContains(t, err, tc.msg)
	}
	for _, s := range []string{ipc.HostConnected, ipc.HostIdle, ipc.HostError} {
		if err := hostProblem(ipc.RemoteHost{State: s}); err != nil {
			t.Errorf("%s: %v", s, err)
		}
	}
	if ExitCode(nil) != 0 || ExitCode(errors.New("x")) != 1 || !errors.Is(&ExitError{Code: 4, Err: ErrSilent}, ErrSilent) {
		t.Error("ExitCode")
	}
}

func TestRemoteHelpListsExitCodes(t *testing.T) {
	out := mustRun(t, "remote", "--help")
	for _, want := range []string{"Remote hosts", "acmd remote add", "4   a Remote host is waiting", "6   a Remote host's fingerprint",
		"add", "browse", "open", "attach", "drop", "connect", "disconnect", "15  a Remote host is disconnected"} {
		if !strings.Contains(out, want) {
			t.Errorf("help lacks %q:\n%s", want, out)
		}
	}
	for _, c := range remoteClientCmds() {
		if !strings.Contains(c.Short+c.Long, "Remote host") {
			t.Errorf("%s's help doesn't say Remote host: %q", c.Name(), c.Short)
		}
	}
}

func TestRemoteAddEditRemove(t *testing.T) {
	f := newFakeDaemon(t)
	f.handle(ipc.OpRemoteHostAdd, func(b json.RawMessage) (any, error) {
		var e ipc.RemoteHostEdit
		_ = json.Unmarshal(b, &e)
		return ipc.RemoteHost{Name: e.Name, Address: e.Address, Fingerprint: cmpOr(e.Fingerprint, "SHA256:fromcert"), OurFingerprint: "SHA256:me"}, nil
	})
	if _, err := acmd(t, "remote", "add", "studio", "studio:7433"); err == nil {
		t.Error("add without a fingerprint or cert")
	}
	if _, err := acmd(t, "remote", "add", "studio", "studio:7433", "--fingerprint", "SHA256:x", "--cert", "c.pem"); err == nil {
		t.Error("add with both")
	}
	out := mustRun(t, "remote", "add", "studio", "studio:7433", "--fingerprint", "SHA256:host")
	for _, want := range []string{`Added the Remote host "studio" (studio:7433), pinned to SHA256:host.`,
		"On studio, authorize this machine: acmd remote authorize SHA256:me", "acmd remote browse studio"} {
		if !strings.Contains(out, want) {
			t.Errorf("add lacks %q:\n%s", want, out)
		}
	}
	mustRun(t, "remote", "add", "lab", "lab:7433", "--cert", "rel/host.pem")
	wd, _ := os.Getwd()
	if !f.calledWith(ipc.OpRemoteHostAdd, `"cert":`+jsonText(t, filepath.Join(wd, "rel/host.pem"))) {
		t.Errorf("the cert path isn't absolute: %v", f.called())
	}

	f.handle(ipc.OpRemoteHostEdit, func(b json.RawMessage) (any, error) {
		var e ipc.RemoteHostEdit
		_ = json.Unmarshal(b, &e)
		return ipc.RemoteHost{Name: cmpOr(e.Name, e.Host), Address: cmpOr(e.Address, "old:1"), Fingerprint: "SHA256:host"}, nil
	})
	if _, err := acmd(t, "remote", "edit", "studio"); err == nil {
		t.Error("edit with nothing to change")
	}
	if _, err := acmd(t, "remote", "edit", "studio", "--fingerprint", "SHA256:x", "--cert", "c.pem"); err == nil {
		t.Error("edit with both")
	}
	out = mustRun(t, "remote", "edit", "studio", "--name", "mini", "--address", "mini:7433")
	if !strings.Contains(out, `Changed the Remote host "mini": mini:7433, pinned to SHA256:host.`) ||
		!f.calledWith(ipc.OpRemoteHostEdit, `"host":"studio"`, `"name":"mini"`) {
		t.Errorf("edit:\n%s\n%v", out, f.called())
	}
	mustRun(t, "remote", "edit", "mini", "--cert", "h.pem")
	if !f.calledWith(ipc.OpRemoteHostEdit, `"cert":`+jsonText(t, filepath.Join(wd, "h.pem"))) {
		t.Errorf("edit --cert: %v", f.called())
	}

	f.reply(ipc.OpRemoteHosts, []ipc.RemoteHost{{Name: "mini", Sessions: 2}, {Name: "lab"}})
	f.reply(ipc.OpRemoteHostRemove, nil)
	if _, err := acmd(t, "remote", "remove", "nope", "--yes"); err == nil {
		t.Error("remove an unknown host")
	}
	_, err := acmd(t, "remote", "remove", "mini")
	errContains(t, err, "pass --yes") // no terminal to ask on
	if f.calledWith(ipc.OpRemoteHostRemove) {
		t.Error("removed without confirmation")
	}
	out = mustRun(t, "remote", "remove", "mini", "--yes")
	if !strings.Contains(out, `Removed the Remote host "mini". Its sessions on mini weren't touched.`) ||
		!f.calledWith(ipc.OpRemoteHostRemove, `"host":"mini"`) {
		t.Errorf("remove:\n%s", out)
	}
	f.fail(ipc.OpRemoteHostRemove, "config is read-only")
	_, err = acmd(t, "remote", "remove", "lab", "--yes")
	errContains(t, err, "config is read-only")
	f.fail(ipc.OpRemoteHostAdd, "there's already a Remote host named \"lab\"")
	_, err = acmd(t, "remote", "add", "lab", "lab:1", "--fingerprint", "SHA256:x")
	errContains(t, err, "already a Remote host")
	f.fail(ipc.OpRemoteHostEdit, "no such host")
	_, err = acmd(t, "remote", "edit", "x", "--name", "y")
	errContains(t, err, "no such host")
}

func TestRemoteList(t *testing.T) {
	f := newFakeDaemon(t)
	f.reply(ipc.OpRemoteHosts, nil)
	if out := mustRun(t, "remote", "list"); !strings.Contains(out, "No Remote hosts. Add one with: acmd remote add") {
		t.Errorf("empty list:\n%s", out)
	}
	if out := mustRun(t, "remote", "list", "--json"); strings.TrimSpace(out) != "[]" {
		t.Errorf("empty --json: %q", out)
	}
	hosts := []ipc.RemoteHost{
		{Name: "studio", Address: "studio:7433", State: ipc.HostConnected, HostName: "Studio", HostVersion: "1.2.0", Sessions: 2},
		{Name: "lab", Address: "lab:7433", State: ipc.HostPending, OurFingerprint: "SHA256:me"},
		{Name: "moved", Address: "m:7433", State: ipc.HostFingerprint, Seen: "SHA256:seen"},
		{Name: "away", Address: "a:7433", State: ipc.HostUnreachable, Error: "connection refused"},
		{Name: "quiet", Address: "q:7433", State: ipc.HostIdle},
		{Name: "fresh", Address: "f:7433", State: ipc.HostConnected},
	}
	f.reply(ipc.OpRemoteHosts, hosts)
	out := mustRun(t, "remote", "list")
	for _, want := range []string{"NAME    ADDRESS      STATE        SESSIONS  NOTE",
		"studio  studio:7433  connected    2         Studio, acmd 1.2.0",
		"lab     lab:7433     pending      0         waiting for approval — your fingerprint is SHA256:me",
		"moved   m:7433       fingerprint  0         fingerprint mismatch: it shows SHA256:seen",
		"away    a:7433       unreachable  0         connection refused",
	} {
		if !strings.Contains(out, want) {
			t.Errorf("list lacks %q:\n%s", want, out)
		}
	}
	var got []ipc.RemoteHost
	must(t, json.Unmarshal([]byte(mustRun(t, "remote", "list", "--json")), &got))
	if len(got) != len(hosts) || got[1].OurFingerprint != "SHA256:me" || got[0].Sessions != 2 {
		t.Errorf("list --json = %+v", got)
	}
}

func TestRemoteConnect(t *testing.T) {
	f := newFakeDaemon(t)
	orig := connectWait
	connectWait = 2 * time.Second
	t.Cleanup(func() { connectWait = orig })

	f.reply(ipc.OpRemoteHostConnect, ipc.RemoteHost{Name: "studio", State: ipc.HostConnecting})
	var mu sync.Mutex
	n := 0
	f.handle(ipc.OpRemoteHosts, func(json.RawMessage) (any, error) {
		mu.Lock()
		defer mu.Unlock()
		n++
		if n < 3 {
			return []ipc.RemoteHost{{Name: "studio", State: ipc.HostConnecting}}, nil
		}
		return []ipc.RemoteHost{{Name: "studio", State: ipc.HostConnected, HostVersion: "1.0"}}, nil
	})
	if out := mustRun(t, "remote", "connect", "studio"); !strings.Contains(out, "Connected to studio (studio, acmd 1.0).") {
		t.Errorf("retry:\n%s", out)
	}
	// A failure before the retry, and the same one after this try (Since moved).
	before, after := time.Unix(1000, 0), time.Unix(2000, 0)
	for state, code := range map[string]int{ipc.HostPending: 4, ipc.HostUnauthorized: 5, ipc.HostFingerprint: 6, ipc.HostVersion: 7,
		ipc.HostUnreachable: 3, ipc.HostDisconnected: 15, ipc.HostError: 1} {
		f.reply(ipc.OpRemoteHostConnect, ipc.RemoteHost{Name: "studio", State: state, Since: before})
		f.reply(ipc.OpRemoteHosts, []ipc.RemoteHost{{Name: "studio", State: state, Since: after, Error: "the host's cert: missing"}})
		if _, err := acmd(t, "remote", "connect", "studio"); ExitCode(err) != code {
			t.Errorf("retry %s: %v (code %d), want %d", state, err, ExitCode(err), code)
		}
	}
	f.reply(ipc.OpRemoteHostConnect, ipc.RemoteHost{Name: "studio", State: ipc.HostError, Since: before})
	f.reply(ipc.OpRemoteHosts, []ipc.RemoteHost{{Name: "studio", State: ipc.HostError, Since: after, Error: "the host's cert: missing"}})
	_, err := acmd(t, "remote", "connect", "studio")
	errContains(t, err, "studio: the host's cert: missing")
	// A failure that never tries again in the wait: it's what it was.
	connectWait = 150 * time.Millisecond
	f.reply(ipc.OpRemoteHostConnect, ipc.RemoteHost{Name: "studio", State: ipc.HostPending, Since: before})
	f.reply(ipc.OpRemoteHosts, []ipc.RemoteHost{{Name: "studio", State: ipc.HostPending, Since: before}})
	if _, err := acmd(t, "remote", "connect", "studio"); ExitCode(err) != 4 {
		t.Errorf("retry with no new try: %v", err)
	}
	// Still connecting when the wait is over.
	connectWait = 150 * time.Millisecond
	f.reply(ipc.OpRemoteHostConnect, ipc.RemoteHost{Name: "studio", State: ipc.HostConnecting})
	f.reply(ipc.OpRemoteHosts, []ipc.RemoteHost{{Name: "studio", State: ipc.HostConnecting}})
	if _, err := acmd(t, "remote", "connect", "studio"); ExitCode(err) != 3 {
		t.Errorf("retry still connecting: %v", err)
	}
	f.reply(ipc.OpRemoteHosts, []ipc.RemoteHost{})
	_, err = acmd(t, "remote", "connect", "studio")
	errContains(t, err, `no Remote host named "studio"`)
	f.fail(ipc.OpRemoteHostConnect, `there's no Remote host named "x"`)
	_, err = acmd(t, "remote", "connect", "x")
	errContains(t, err, "no Remote host")
}

func TestRemoteDisconnect(t *testing.T) {
	f := newFakeDaemon(t)
	var got ipc.RemoteHostRef
	f.handle(ipc.OpRemoteHostDisconnect, func(data json.RawMessage) (any, error) {
		must(t, json.Unmarshal(data, &got))
		return ipc.RemoteHost{Name: "studio", State: ipc.HostDisconnected}, nil
	})
	out := mustRun(t, "remote", "disconnect", "studio")
	if got.Host != "studio" || out != "Disconnected from studio. Connect again with: acmd remote connect studio\n" {
		t.Errorf("disconnect sent %+v, said %q", got, out)
	}
	f.fail(ipc.OpRemoteHostDisconnect, `there's no Remote host named "x"`)
	_, err := acmd(t, "remote", "disconnect", "x")
	errContains(t, err, "no Remote host")

	// A command that needs a disconnected host says how to connect it, with its exit code.
	f.reply(ipc.OpRemoteHosts, []ipc.RemoteHost{{Name: "studio", State: ipc.HostDisconnected}})
	f.fail(ipc.OpRemoteBrowse, "studio is disconnected: connect it first")
	_, err = acmd(t, "remote", "browse", "studio")
	if ExitCode(err) != 15 {
		t.Errorf("browse a disconnected host: %v (code %d)", err, ExitCode(err))
	}
	errContains(t, err, "acmd remote connect studio")
	if out := mustRun(t, "remote", "list"); !strings.Contains(out, "you disconnected it: acmd remote connect studio") {
		t.Errorf("list:\n%s", out)
	}
}

func TestRemoteBrowse(t *testing.T) {
	f := newFakeDaemon(t)
	now = func() time.Time { return time.Date(2026, 1, 1, 12, 0, 0, 0, time.UTC) }
	t.Cleanup(func() { now = time.Now })
	b := ipc.RemoteBrowse{Host: "studio", Sessions: ipc.SessionsOf(sampleSessions)}
	b.Sessions[0].LastEventAt = now().Add(-5 * time.Minute)
	f.reply(ipc.OpRemoteBrowse, b)
	out := mustRun(t, "remote", "browse", "studio")
	lines := strings.Split(out, "\n")
	if !strings.HasPrefix(lines[0], "ID  STATUS") || !strings.Contains(lines[1], "busy•") || !strings.Contains(lines[1], "auth") ||
		!strings.Contains(lines[1], "5m") || !strings.HasPrefix(lines[1], "r1 ") || !strings.Contains(out, "(unnamed)") {
		t.Errorf("browse:\n%s", out)
	}
	var got []ipc.Session
	must(t, json.Unmarshal([]byte(mustRun(t, "remote", "browse", "studio", "--json")), &got))
	if len(got) != 4 || got[0].ID != "r1" || got[0].Host != "studio" || got[1].Name != "docs" {
		t.Errorf("browse --json = %+v", got)
	}
	f.reply(ipc.OpRemoteBrowse, ipc.RemoteBrowse{Host: "studio", Sessions: []*ipc.Session{}})
	if out := mustRun(t, "remote", "browse", "studio"); !strings.Contains(out, "studio has no sessions yet") {
		t.Errorf("empty browse:\n%s", out)
	}
	if out := mustRun(t, "remote", "browse", "studio", "--json"); !strings.Contains(out, "[]") {
		t.Errorf("empty browse --json:\n%s", out)
	}
}

// TestRemoteExitCodes: a call that fails because the host can't be used
// exits with that state's code; any other failure exits 1.
func TestRemoteExitCodes(t *testing.T) {
	f := newFakeDaemon(t)
	fakeAttach(t, true, nil)
	f.fail(ipc.OpRemoteBrowse, "studio isn't connected")
	f.fail(ipc.OpRemoteNew, "studio isn't connected")
	for state, code := range map[string]int{ipc.HostUnreachable: 3, ipc.HostPending: 4, ipc.HostUnauthorized: 5,
		ipc.HostFingerprint: 6, ipc.HostVersion: 7, ipc.HostConnected: 1, ipc.HostError: 1} {
		f.reply(ipc.OpRemoteHosts, []ipc.RemoteHost{{Name: "studio", State: state}})
		for _, args := range [][]string{{"remote", "browse", "studio"}, {"remote", "attach", "studio", "1"}, {"new", "--on", "studio"}} {
			if _, err := acmd(t, args...); err == nil || ExitCode(err) != code {
				t.Errorf("%s with %s: %v (code %d), want %d", strings.Join(args, " "), state, err, ExitCode(err), code)
			}
		}
	}
	f.reply(ipc.OpRemoteHosts, []ipc.RemoteHost{})
	_, err := acmd(t, "remote", "browse", "studio")
	errContains(t, err, "studio isn't connected")
	if ExitCode(err) != 1 {
		t.Errorf("unknown host: code %d", ExitCode(err))
	}
	f.fail(ipc.OpRemoteHosts, "boom")
	if _, err := acmd(t, "remote", "browse", "studio"); ExitCode(err) != 1 {
		t.Errorf("hosts unavailable: code %d", ExitCode(err))
	}
}

// fakeAttach records attaches instead of taking over the terminal.
func fakeAttach(t *testing.T, terminal bool, err error) *[]string {
	t.Helper()
	var sockets []string
	origAttach, origTerm := attachTerminal, stdinTerminal
	attachTerminal = func(_ context.Context, socket string) error {
		sockets = append(sockets, socket)
		return err
	}
	stdinTerminal = func(*cobra.Command) bool { return terminal }
	t.Cleanup(func() { attachTerminal, stdinTerminal = origAttach, origTerm })
	return &sockets
}

// acmd remote attach (or open) attaches to a host's session through its
// socket here: the host's sessions are here already, as its tree has them.
func TestRemoteAttach(t *testing.T) {
	f := newFakeDaemon(t)
	f.reply(ipc.OpRemoteBrowse, sampleBrowse)
	fakeAttach(t, false, nil)
	_, err := acmd(t, "remote", "attach", "studio", "r2")
	errContains(t, err, "needs a terminal")

	sockets := fakeAttach(t, true, nil)
	mustRun(t, "remote", "attach", "studio", "r2")
	mustRun(t, "remote", "open", "studio", "r1")
	if len(*sockets) != 2 || (*sockets)[0] != f.p.HostSocket("r2") || (*sockets)[1] != f.p.HostSocket("r1") {
		t.Errorf("attach: %v", *sockets)
	}
	fakeAttach(t, true, errors.New("socket gone"))
	_, err = acmd(t, "remote", "attach", "studio", "r2")
	errContains(t, err, "socket gone")
	for _, sel := range []string{"zzz", "docs", "#1"} {
		_, err = acmd(t, "remote", "attach", "studio", sel)
		errContains(t, err, `studio has no session "`+sel+`"`)
	}
}

func TestNewOn(t *testing.T) {
	f := newFakeDaemon(t)
	f.handle(ipc.OpRemoteNew, func(b json.RawMessage) (any, error) {
		var r ipc.RemoteNewRequest
		_ = json.Unmarshal(b, &r)
		return core.Session{ID: "01HZZZZZZZZZZZZZZZZZZZZZZZ", Name: r.Name, Cwd: "/home/me/" + strings.TrimPrefix(r.Dir, "~/"), Host: r.Host}, nil
	})
	// "Work" on studio, and one of the same name here: a session started on
	// studio goes in studio's.
	f.reply(ipc.OpSnapshot, ipc.Snapshot{Groups: ipc.GroupsOf([]*core.Group{{ID: "g0", Name: "Work"}, {ID: "g1", Name: "Work", Host: "studio"}})})
	f.reply(ipc.OpMutate, core.Group{ID: "g2", Name: "New"})

	out := mustRun(t, "new", "--on", "studio", "--dir", "~/api", "--harness", "terminal", "--name", "api", "--prompt", "hi")
	if !strings.Contains(out, `Started "api" on studio in /home/me/api`) ||
		!f.calledWith(ipc.OpRemoteNew, `"host":"studio"`, `"dir":"~/api"`, `"harness_kind":"terminal"`, `"name":"api"`, `"prompt":"hi"`) {
		t.Errorf("new --on:\n%s\n%v", out, f.called())
	}
	mustRun(t, "new", "--on", "studio", "--group", "g1", "--", "fix", "it")
	if !f.calledWith(ipc.OpRemoteNew, `"dir":"~"`, `"prompt":"fix it"`, `"group_id":"g1"`) {
		t.Errorf("new --on with a group: %v", f.called())
	}
	mustRun(t, "new", "--on", "studio", "--branch", "fix-login")
	if !f.calledWith(ipc.OpRemoteNew, `"worktree":true`, `"branch":"fix-login"`) {
		t.Errorf("new --on --branch: %v", f.called())
	}
	mustRun(t, "new", "--on", "studio", "--new-group", "New")
	if !f.calledWith(ipc.OpRemoteNew, `"group_id":"g2"`) || !f.calledWith(ipc.OpMutate, `"kind":"group.create"`, `"host":"studio"`) {
		t.Errorf("new --on created no group on studio: %v", f.called())
	}
	// A group is its id on that host: here's g0 isn't studio's.
	for _, g := range []string{"Work", "g0"} {
		_, err := acmd(t, "new", "--on", "studio", "--group", g)
		errContains(t, err, `studio has no group "`+g+`"`)
	}
	for _, args := range [][]string{
		{"new", "--on", "studio", "--cwd", "/tmp"},
		{"new", "--on", "studio", "--remote"},
		{"new", "--on", "studio", "--description", "x"},
	} {
		_, err := acmd(t, args...)
		errContains(t, err, "isn't for a session on a Remote host")
	}
	_, err := acmd(t, "new", "--dir", "~/api")
	errContains(t, err, "--dir is the folder on a Remote host")
	_, err = acmd(t, "new", "--on", "studio", "--prompt", "a", "--", "b")
	errContains(t, err, "not both")
	// A harness by name is the host's: its list says which.
	f.reply(ipc.OpRemoteHarnesses, api.Harnesses{Harnesses: []api.Harness{{ID: "hw", Name: "Work", Kind: core.HarnessClaude}}})
	mustRun(t, "new", "--on", "studio", "--harness", "work")
	if !f.calledWith(ipc.OpRemoteNew, `"harness_id":"hw"`, `"harness_kind":"claude"`) {
		t.Errorf("new --on --harness work: %v", f.called())
	}
	_, err = acmd(t, "new", "--on", "studio", "--harness", "copilot")
	errContains(t, err, `there's no harness "copilot"`)
	f.fail(ipc.OpSnapshot, "no snapshot")
	_, err = acmd(t, "new", "--on", "studio", "--group", "x")
	errContains(t, err, "no snapshot")
}

func TestRemoteCompletion(t *testing.T) {
	f := newFakeDaemon(t)
	must(t, os.MkdirAll(f.p.ConfigDir, 0o700))
	must(t, os.WriteFile(f.p.Config(), []byte("[[remote.hosts]]\nname = \"studio\"\naddress = \"s:7433\"\nfingerprint = \"SHA256:x\"\n\n"+
		"[[remote.hosts]]\nname = \"lab\"\naddress = \"l:7433\"\nfingerprint = \"SHA256:y\"\n"), 0o600))
	f.reply(ipc.OpSnapshot, ipc.Snapshot{Sessions: ipc.SessionsOf([]*core.Session{
		{ID: "r1", Name: "auth", Host: "studio", Kind: core.KindHosted}, {ID: "r2", Name: "two words", Host: "studio", Kind: core.KindHosted},
		{ID: "r3", Host: "studio", Kind: core.KindHosted}, {ID: "loc", Name: "local", Kind: core.KindHosted},
		{ID: "L2", Host: "lab", Status: core.StatusArchived, Kind: core.KindHosted}})})

	complete := func(args ...string) string {
		t.Helper()
		return mustRun(t, append([]string{cobra.ShellCompRequestCmd}, args...)...)
	}
	for _, tc := range []struct {
		args      []string
		want, not []string
	}{
		{[]string{"remote", "browse", ""}, []string{"studio", "lab"}, nil},
		{[]string{"remote", "browse", "studio", ""}, nil, []string{"lab"}},
		{[]string{"remote", "edit", ""}, []string{"studio", "lab"}, nil},
		{[]string{"remote", "open", ""}, []string{"studio", "lab"}, nil},
		{[]string{"remote", "open", "studio", ""}, []string{"r1\tauth", "r2\ttwo words", "r3\t(unnamed)"}, []string{"auth\t", "two words\t"}},
		{[]string{"attach", ""}, []string{"r1\tauth on studio", "loc\tlocal"}, []string{"L2"}},
		{[]string{"remote", "attach", "studio", "a", ""}, nil, []string{"auth"}},
		{[]string{"new", "--on", ""}, []string{"studio", "lab"}, nil},
	} {
		out := complete(tc.args...)
		for _, w := range tc.want {
			if !strings.Contains(out, w) {
				t.Errorf("complete %q lacks %q:\n%s", tc.args, w, out)
			}
		}
		for _, n := range tc.not {
			if strings.Contains(out, n) {
				t.Errorf("complete %q has %q:\n%s", tc.args, n, out)
			}
		}
	}
	// No daemon: no sessions, and nothing is started.
	f.fail(ipc.OpSnapshot, "down")
	if out := complete("remote", "open", "studio", ""); strings.Contains(out, "r1") {
		t.Errorf("completion without a snapshot:\n%s", out)
	}
}

func TestCompletionWithoutADaemon(t *testing.T) {
	isolate(t)
	if got := hostSessionNames(context.Background(), "studio"); got != nil {
		t.Errorf("sessions without a daemon: %v", got)
	}
	if got := hostNames(); got != nil {
		t.Errorf("hosts without a config: %v", got)
	}
}

func TestListShowsTheHost(t *testing.T) {
	now = func() time.Time { return time.Date(2026, 1, 1, 12, 0, 0, 0, time.UTC) }
	t.Cleanup(func() { now = time.Now })
	g := &core.Group{ID: "default", Name: "Default"}
	rows := []listRow{
		{Group: g, Session: &core.Session{ID: "a", Name: "auth", Kind: core.KindHosted, Host: "studio", RemoteID: "r1", Status: core.StatusBusy}},
		{Group: g, Session: &core.Session{ID: "b", Name: "old", Kind: core.KindHosted, Host: "lab", RemoteID: "r9", HostGone: true, Status: core.StatusPaused}},
		{Group: g, Session: &core.Session{ID: "c", Name: "here", Kind: core.KindHosted, Status: core.StatusDone}},
	}
	var b strings.Builder
	must(t, writeListTable(&b, rows))
	for _, want := range []string{"↗ studio", "↗ lab (gone)", "acmd"} {
		if !strings.Contains(b.String(), want) {
			t.Errorf("list lacks %q:\n%s", want, b.String())
		}
	}
	b.Reset()
	var sessions []*core.Session
	for _, r := range rows {
		sessions = append(sessions, r.Session)
	}
	must(t, writeListJSON(&b, snapshotOf(ipc.Snapshot{Sessions: ipc.SessionsOf(sessions)}), rows))
	var got []ipc.Session
	must(t, json.Unmarshal([]byte(b.String()), &got))
	if got[0].Host != "studio" || got[0].RemoteID != "r1" || !got[1].HostGone || got[2].Host != "" {
		t.Errorf("list --json = %+v", got)
	}
	if n := strings.Count(b.String(), `"host":`); n != 2 {
		t.Errorf("host in %d rows, want the 2 on hosts:\n%s", n, b.String())
	}
}

func TestBeforeDetach(t *testing.T) {
	for _, tc := range []struct {
		in       string
		detach   bool
		want     string
		detached bool
	}{
		{"abc", true, "abc", false},
		{"ab\x1dcd", true, "ab", true},
		{"\x1d", true, "", true},
		{"ab\x1dcd", false, "ab\x1dcd", false},
		// Ctrl+] with the kitty keyboard protocol on, as under Claude Code.
		{"ab\x1b[93;5ucd", true, "ab", true},
		{"\x1b[93;5:1u", true, "", true},
		{"\x1b[93;5:2u", true, "", true},
		{"\x1b[93;69u", true, "", true},               // Caps Lock on
		{"\x1b[93:125;5;29u", true, "", true},         // alternate keys and text
		{"\x1b[93;5:3u", true, "\x1b[93;5:3u", false}, // the release
		{"\x1b[93;6u", true, "\x1b[93;6u", false},     // Ctrl+Shift+]
		{"\x1b[93;3u", true, "\x1b[93;3u", false},     // Alt+]
		{"\x1b[93;5u", false, "\x1b[93;5u", false},
		// xterm's modifyOtherKeys.
		{"x\x1b[27;5;93~y", true, "x", true},
		{"\x1b[27;2;93~", true, "\x1b[27;2;93~", false},
		// The first Ctrl+] counts.
		{"a\x1b[93;6ub\x1dc", true, "a\x1b[93;6ub", true},
		{"a\x1b[93;5ub\x1dc", true, "a", true},
	} {
		got, d := beforeDetach([]byte(tc.in), tc.detach)
		if string(got) != tc.want || d != tc.detached {
			t.Errorf("%q: %q %v", tc.in, got, d)
		}
	}
}

// pipeStdin makes the attach read a pipe, and returns its writing end.
func pipeStdin(t *testing.T) (r, w *os.File) {
	t.Helper()
	r, w, err := os.Pipe()
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { r.Close(); w.Close() })
	old := attachStdin
	attachStdin = r
	t.Cleanup(func() { attachStdin = old })
	return r, w
}

// Typed after an attach ends, keys reach what reads stdin next (the terminal
// UI's list), not a reader the attach left behind.
func TestAttachInputStopsWithTheAttach(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("a pipe isn't the console: only the console's reads can be canceled")
	}
	r, w := pipeStdin(t)
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	in, stop := readInput(ctx, cancel, true)
	if _, err := w.WriteString("ls\r"); err != nil {
		t.Fatal(err)
	}
	select {
	case b := <-in:
		if string(b) != "ls\r" {
			t.Errorf("attached input %q", b)
		}
	case <-time.After(5 * time.Second):
		t.Fatal("no input while attached")
	}
	stop()
	if _, err := w.WriteString("j"); err != nil {
		t.Fatal(err)
	}
	buf := make([]byte, 8)
	_ = r.SetReadDeadline(time.Now().Add(5 * time.Second))
	n, err := r.Read(buf)
	if err != nil || string(buf[:n]) != "j" {
		t.Errorf("after the attach: %q, %v; want the key for the next reader", buf[:n], err)
	}
}

func TestAttachInputDetachesOnKittyCtrlBracket(t *testing.T) {
	_, w := pipeStdin(t)
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	in, stop := readInput(ctx, cancel, true)
	defer stop()
	if _, err := w.WriteString("hi\x1b[93;5u"); err != nil {
		t.Fatal(err)
	}
	select {
	case <-ctx.Done():
	case <-time.After(5 * time.Second):
		t.Fatal("Ctrl+] in the kitty form didn't detach")
	}
	if b := <-in; string(b) != "hi" {
		t.Errorf("input before the detach = %q", b)
	}
}

func TestAttachRefusesItsOwnSession(t *testing.T) {
	t.Setenv("ACMD_SESSION_ID", "01ME")
	s := &core.Session{ID: "01ME", Name: "shell"}
	err := notOwnSession(s, attachWhat(s))
	if err == nil || !strings.Contains(err.Error(), `this terminal is "shell"`) {
		t.Errorf("own session: %v", err)
	}
	if err := notOwnSession(&core.Session{ID: "01OTHER"}, "other"); err != nil {
		t.Errorf("another session: %v", err)
	}
	// A host's session with the same id is another machine's.
	if err := notOwnSession(&core.Session{ID: "01ME", Host: "studio"}, "on studio"); err != nil {
		t.Errorf("a host's session: %v", err)
	}
}

// TestRemoteHostsEndToEnd: a real daemon is its own Remote host, over
// loopback, so each state's exit code comes from a real connection.
func TestRemoteHostsEndToEnd(t *testing.T) {
	p, port := remoteEnv(t)
	addr := "127.0.0.1:" + strconv.Itoa(port)
	mustRun(t, "remote", "hosting", "on")
	me, err := identity.Ensure(p.RemoteIdentityDir())
	must(t, err)

	out := mustRun(t, "remote", "add", "self", addr, "--fingerprint", me.Fingerprint())
	if !strings.Contains(out, "acmd remote authorize "+me.Fingerprint()) {
		t.Errorf("add:\n%s", out)
	}
	// Not authorized yet: waiting for approval.
	_, err = acmd(t, "remote", "browse", "self")
	if ExitCode(err) != exitPending {
		t.Errorf("browse before approval: %v (code %d)", err, ExitCode(err))
	}
	if out := mustRun(t, "remote", "list"); !strings.Contains(out, "waiting for approval — your fingerprint is "+me.Fingerprint()) {
		t.Errorf("list while pending:\n%s", out)
	}
	mustRun(t, "remote", "authorize", me.Fingerprint(), "--name", "me")
	if out := mustRun(t, "remote", "connect", "self"); !strings.Contains(out, "Connected to self") {
		t.Errorf("retry after approval:\n%s", out)
	}
	if out := mustRun(t, "remote", "browse", "self"); !strings.Contains(out, "self has no sessions yet") {
		t.Errorf("browse:\n%s", out)
	}

	// Pinned to another fingerprint.
	other, err := identity.Ensure(filepath.Join(p.StateDir, "other"))
	must(t, err)
	mustRun(t, "remote", "add", "wrong", addr, "--fingerprint", other.Fingerprint())
	_, err = acmd(t, "remote", "browse", "wrong")
	if ExitCode(err) != exitFingerprint || !strings.Contains(err.Error(), "it shows "+me.Fingerprint()) {
		t.Errorf("browse a mismatched host: %v (code %d)", err, ExitCode(err))
	}
	_, err = acmd(t, "new", "--on", "wrong")
	if ExitCode(err) != exitFingerprint {
		t.Errorf("new --on a mismatched host: %v (code %d)", err, ExitCode(err))
	}

	// Nothing listening.
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	must(t, err)
	closed := ln.Addr().String()
	_ = ln.Close()
	mustRun(t, "remote", "add", "gone", closed, "--fingerprint", me.Fingerprint())
	if _, err := acmd(t, "remote", "browse", "gone"); ExitCode(err) != exitUnreachable {
		t.Errorf("browse an unreachable host: %v (code %d)", err, ExitCode(err))
	}

	mustRun(t, "remote", "remove", "gone", "--yes")
	if out := mustRun(t, "remote", "list"); strings.Contains(out, "gone") {
		t.Errorf("list after remove:\n%s", out)
	}
	mustRun(t, "remote", "edit", "wrong", "--fingerprint", me.Fingerprint())
	if out := mustRun(t, "remote", "connect", "wrong"); !strings.Contains(out, "Connected to wrong") {
		t.Errorf("retry after the edit:\n%s", out)
	}

	// Hosting can't listen on a port that's taken, without the fallback.
	taken, err := net.Listen("tcp", "127.0.0.1:0")
	must(t, err)
	defer taken.Close()
	mustRun(t, "remote", "hosting", "off")
	mustRun(t, "config", "set", "remote.host.port_fallback", "false")
	mustRun(t, "config", "set", "remote.host.port", strconv.Itoa(taken.Addr().(*net.TCPAddr).Port))
	if _, err := acmd(t, "remote", "hosting", "on"); ExitCode(err) != exitPortTaken {
		t.Errorf("hosting on a taken port: %v (code %d)", err, ExitCode(err))
	}
}

// --host runs a command's ops on a Remote host, through this machine's daemon
// (remote.call); commands for this machine only refuse it.
func TestHostFlagRunsOpsOnTheHost(t *testing.T) {
	f := newFakeDaemon(t)
	var inner []string
	f.handle(ipc.OpRemoteCall, func(data json.RawMessage) (any, error) {
		var rc ipc.RemoteCall
		if err := json.Unmarshal(data, &rc); err != nil || rc.Host != "studio" {
			return nil, fmt.Errorf("bad call %s", data)
		}
		inner = append(inner, rc.Op+" "+string(rc.Data))
		switch rc.Op {
		case ipc.OpSnapshot:
			return ipc.Snapshot{Sessions: ipc.SessionsOf([]*core.Session{{ID: "h1", Name: "api", Kind: core.KindHosted, Status: core.StatusPaused}})}, nil
		case ipc.OpSessionScreen:
			return ipc.Screen{ID: "h1", Text: "on the host", Lines: 1, Total: 1}, nil
		case ipc.OpNew:
			return ipc.SessionOf(&core.Session{ID: "h2", Name: "new", Cwd: "/home/me"}), nil
		case ipc.OpMutate:
			return ipc.Results{Results: []ipc.Result{{ID: "h1", OK: true}}}, nil
		}
		return nil, &ipc.RemoteError{Msg: "studio: can't", Code: "forbidden"}
	})
	if out := mustRun(t, "--host", "studio", "screen", "h1"); out != "on the host\n" {
		t.Errorf("screen = %q", out)
	}
	if out := mustRun(t, "--host", "studio", "new"); !strings.Contains(out, `Started "new"`) || !strings.Contains(inner[len(inner)-1], `"cwd":"~"`) {
		t.Errorf("new: %s %v", out, inner)
	}
	mustRun(t, "--host", "studio", "rename", "h1", "--to", "x")
	if !strings.Contains(inner[len(inner)-1], `"kind":"session.rename"`) {
		t.Errorf("rename went as %v", inner)
	}
	_, err := acmd(t, "--host", "studio", "resume", "h1")
	errContains(t, err, "studio: can't") // the host's refusal
	_, err = acmd(t, "--host", "studio", "uninstall")
	errContains(t, err, "acmd uninstall runs on this machine only")
	_, err = acmd(t, "--host", "studio", "new", "--on", "lab")
	errContains(t, err, "give one")
	t.Setenv("ACMD_HOST", "studio")
	if out := mustRun(t, "screen", "h1"); out != "on the host\n" {
		t.Errorf("ACMD_HOST: %q", out)
	}
}

// jsonText is s as a JSON string: a Windows path's backslashes escaped.
func jsonText(t *testing.T, s string) string {
	t.Helper()
	b, err := json.Marshal(s)
	if err != nil {
		t.Fatal(err)
	}
	return string(b)
}

// Stdin that can't be watched (/dev/null, as under CI) is still read: the
// attach sees its end, not closed input.
func TestAttachInputReadsStdinItCantWatch(t *testing.T) {
	old := attachStdin
	t.Cleanup(func() { attachStdin = old })
	f, err := os.Open(os.DevNull)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { f.Close() })
	attachStdin = devNull{f}
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	in, stop := readInput(ctx, cancel, true)
	stop()
	select {
	case _, ok := <-in:
		if !ok {
			t.Error("input closed")
		}
	case <-time.After(100 * time.Millisecond):
	}
}

// devNull is /dev/null with an fd cancelreader won't accept.
type devNull struct{ *os.File }

func (devNull) Fd() uintptr { return ^uintptr(0) }
