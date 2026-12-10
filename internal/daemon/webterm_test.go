package daemon

import (
	"context"
	"encoding/binary"
	"net/http"
	"os"
	"path/filepath"
	"runtime"
	"strings"
	"testing"
	"time"

	"github.com/coder/websocket"

	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/term"
)

func openTerminal(t *testing.T, at, id string) *websocket.Conn {
	t.Helper()
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	c, res, err := websocket.Dial(ctx, "ws://"+at+"/term/"+id, &websocket.DialOptions{HTTPHeader: http.Header{"Origin": {"http://" + at}}})
	if err != nil {
		t.Fatal(err)
	}
	if res.Body != nil {
		_ = res.Body.Close()
	}
	t.Cleanup(func() { _ = c.CloseNow() })
	return c
}

func frame(typ byte, payload string) []byte {
	return append(binary.BigEndian.AppendUint32([]byte{typ}, uint32(len(payload))), payload...)
}

// until reads a terminal's output until it has want, or it closes.
func until(t *testing.T, c *websocket.Conn, want string) (string, error) {
	t.Helper()
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	var out strings.Builder
	for {
		_, b, err := c.Read(ctx)
		if err != nil {
			return out.String(), err
		}
		out.Write(b)
		if want != "" && strings.Contains(out.String(), want) {
			return out.String(), nil
		}
	}
}

func TestWebTerminal(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("no pty there, so no sessions of its own")
	}
	p := testPaths(t)
	id := seedHosted(t, p, "c1")[0]
	_, at := webDaemon(t, p)

	c := openTerminal(t, at, "nope")
	if _, err := until(t, c, ""); websocket.CloseStatus(err) != webTermGone {
		t.Errorf("a session with no terminal closes with %v", err)
	}

	srv := &term.Server{Socket: p.HostSocket(id), Shell: []string{"/bin/sh"}, Dir: t.TempDir(), Env: []string{"PS1=$ ", "PATH=/usr/bin:/bin"}}
	done := make(chan error, 1)
	go func() { done <- srv.Serve(context.Background()) }()
	for i := 0; !term.Running(p.HostSocket(id)); i++ {
		if i > 200 {
			t.Fatal("the terminal didn't start")
		}
		time.Sleep(10 * time.Millisecond)
	}
	c = openTerminal(t, at, id)
	write := func(b []byte) {
		t.Helper()
		if err := c.Write(context.Background(), websocket.MessageBinary, b); err != nil {
			t.Fatal(err)
		}
	}
	write(frame('a', "\x00\x01\x00\x1e\x00\x64"))
	write(frame('i', "stty size; echo a$((1+1))b\n"))
	if out, err := until(t, c, "a2b"); err != nil || !strings.Contains(out, "30 100") {
		t.Errorf("output %q, %v", out, err)
	}
	// A second page has the screen as it is.
	if err := openTerminal(t, at, id).Write(context.Background(), websocket.MessageBinary, frame('a', "\x00\x01\x00\x00\x00\x00")); err != nil {
		t.Fatal(err)
	}
	write(frame('i', "exit\n"))
	if _, err := until(t, c, ""); websocket.CloseStatus(err) != webTermEnded {
		t.Errorf("a terminal that ended closes with %v", err)
	}
	must(t, <-done)
}

func TestSessionFile(t *testing.T) {
	if runtime.GOOS == "windows" {
		t.Skip("it has no sessions of its own")
	}
	p := testPaths(t)
	id := seedHosted(t, p, "c1")[0]
	start(t, p)
	c := dial(t, p)
	save := func(f ipc.SessionFile) (string, error) {
		f.ID = id
		var out ipc.SessionFileSaved
		err := c.Call(ipc.OpSessionFile, f, &out)
		return out.Path, err
	}
	dir := p.SessionFiles(id)
	for name, want := range map[string]string{
		"shot.png": "shot.png", "../../etc/passwd": "passwd", `C:\x\y.txt`: "y.txt", ".bashrc": "bashrc", "": "file", "a\nb\x1b.md": "ab.md",
		strings.Repeat("é", 200) + ".txt": strings.Repeat("é", 50) + ".txt",
	} {
		path, err := save(ipc.SessionFile{Name: name, Data: []byte("x")})
		if err != nil || path != filepath.Join(dir, want) {
			t.Errorf("%q saved as %q, %v", name, path, err)
		}
	}
	// The same name again is another file, and parts add to the one named.
	path, err := save(ipc.SessionFile{Name: "shot.png", Data: []byte("one ")})
	if err != nil || filepath.Base(path) != "shot-2.png" {
		t.Fatalf("saved as %q, %v", path, err)
	}
	if again, err := save(ipc.SessionFile{Path: path, Data: []byte("two")}); err != nil || again != path {
		t.Errorf("the next part: %q, %v", again, err)
	}
	if b, _ := os.ReadFile(path); string(b) != "one two" {
		t.Errorf("saved %q", b)
	}
	if st, err := os.Stat(path); err != nil || st.Mode().Perm() != 0o600 {
		t.Errorf("mode %v, %v", st.Mode(), err)
	}

	outside := filepath.Join(t.TempDir(), "mine.txt")
	must(t, os.WriteFile(outside, []byte("mine"), 0o600))
	must(t, os.Symlink(outside, filepath.Join(dir, "link")))
	for _, bad := range []string{outside, filepath.Join(dir, "link"), filepath.Join(dir, "nope"), dir + "/../" + id + "/shot.png"} {
		if _, err := save(ipc.SessionFile{Path: bad, Data: []byte("!")}); err == nil {
			t.Errorf("added to %s", bad)
		}
	}
	if b, _ := os.ReadFile(outside); string(b) != "mine" {
		t.Errorf("a file outside now has %q", b)
	}
	if _, err := save(ipc.SessionFile{Name: "big", Data: make([]byte, ipc.SessionFileChunk+1)}); err == nil {
		t.Error("a part over the limit was saved")
	}
	must(t, os.Truncate(path, ipc.SessionFileMax))
	if _, err := save(ipc.SessionFile{Path: path, Data: []byte("x")}); err == nil || !strings.Contains(err.Error(), "50 MB") {
		t.Errorf("a file over the limit: %v", err)
	}

	// They go with the session.
	must(t, c.Call(ipc.OpMutate, ipc.Mutation{Kind: ipc.MutArchive, Targets: ipc.Here(id)}, nil))
	if _, err := save(ipc.SessionFile{Name: "late"}); err == nil {
		t.Error("saved for an archived session")
	}
	must(t, c.Call(ipc.OpMutate, ipc.Mutation{Kind: ipc.MutPurge, Targets: ipc.Here(id)}, nil))
	if _, err := os.Stat(dir); !os.IsNotExist(err) {
		t.Errorf("its files are still there: %v", err)
	}
}
