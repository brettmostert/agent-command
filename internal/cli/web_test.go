package cli

import (
	"encoding/json"
	"errors"
	"net"
	"net/http"
	"path/filepath"
	"strconv"
	"strings"
	"testing"

	"github.com/brettmostert/agent-command/internal/ipc"
)

func freePort(t *testing.T) int {
	t.Helper()
	ln, err := net.Listen("tcp", "127.0.0.1:0")
	must(t, err)
	defer ln.Close()
	return ln.Addr().(*net.TCPAddr).Port
}

// acmd web against a real daemon: on at a port, open, taken, off.
func TestWebCommand(t *testing.T) {
	remoteEnv(t)
	var opened string
	old := openBrowser
	t.Cleanup(func() { openBrowser = old })
	openBrowser = func(url string) error { opened = url; return nil }

	if out := mustRun(t, "web"); !strings.Contains(out, "Web UI: off") {
		t.Errorf("at first: %s", out)
	}
	if _, err := acmd(t, "web", "open"); err == nil || !strings.Contains(err.Error(), "acmd web on") {
		t.Errorf("open while off: %v", err)
	}

	port := freePort(t)
	url := "http://localhost:" + strconv.Itoa(port)
	if out := mustRun(t, "web", "on", "--port", strconv.Itoa(port)); !strings.Contains(out, "on, at "+url) {
		t.Fatalf("on: %s", out)
	}
	res, err := http.Get(url)
	must(t, err)
	_ = res.Body.Close()
	if res.StatusCode != http.StatusOK {
		t.Errorf("the page: %s", res.Status)
	}
	mustRun(t, "web", "open")
	if opened != url {
		t.Errorf("opened %q", opened)
	}
	openBrowser = func(string) error { return errors.New("no browser") }
	if _, err := acmd(t, "web", "open"); err == nil || !strings.Contains(err.Error(), url) {
		t.Errorf("with no browser: %v", err)
	}

	var st ipc.WebStatus
	must(t, json.Unmarshal([]byte(mustRun(t, "web", "--json")), &st))
	if !st.Enabled || !st.Listening || st.Port != port || st.URL != url {
		t.Errorf("--json: %+v", st)
	}

	taken, err := net.Listen("tcp", "127.0.0.1:0")
	must(t, err)
	defer taken.Close()
	out, err := acmd(t, "web", "on", "--port", strconv.Itoa(taken.Addr().(*net.TCPAddr).Port))
	if ExitCode(err) != exitPortTaken || !strings.Contains(out, "taken by another program") {
		t.Errorf("a taken port: %v (code %d)\n%s", err, ExitCode(err), out)
	}
	if _, err := acmd(t, "web", "open"); ExitCode(err) != exitPortTaken {
		t.Errorf("open while it can't listen: %v", err)
	}

	if out := mustRun(t, "web", "off"); !strings.Contains(out, "off") {
		t.Errorf("off: %s", out)
	}
	if res, err := http.Get(url); err == nil {
		_ = res.Body.Close()
		t.Error("still serving after off")
	}
	if _, err := acmd(t, "web", "on", "--port", "70000"); err == nil {
		t.Error("a port out of range was taken")
	}
}

func TestBrowserCommand(t *testing.T) {
	for goos, want := range map[string]string{"darwin": "open", "linux": "xdg-open", "windows": "rundll32"} {
		name, args := browserCommand(goos, "http://localhost:7434")
		if filepath.Base(name) != want || args[len(args)-1] != "http://localhost:7434" {
			t.Errorf("%s: %s %v", goos, name, args)
		}
	}
}
