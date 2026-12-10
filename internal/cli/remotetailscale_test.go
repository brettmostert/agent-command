package cli

import (
	"bytes"
	"context"
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/brettmostert/agent-command/internal/ipc"
	"github.com/brettmostert/agent-command/internal/paths"
	"github.com/brettmostert/agent-command/internal/remote/tailnet"
	"github.com/brettmostert/agent-command/internal/remote/tailnet/tailnettest"
	"github.com/brettmostert/agent-command/internal/version"
)

func TestTailscaleCommandsWithTheNodeOff(t *testing.T) {
	daemonEnv(t)
	out, err := run(t, "acmd", "remote", "tailscale")
	if err != nil || !strings.Contains(out, "Tailscale:   off (turn it on with: acmd remote tailscale on)") {
		t.Errorf("status = %q, %v", out, err)
	}
	out, err = run(t, "acmd", "remote", "tailscale", "status", "--json")
	var st ipc.TailscaleStatus
	if err != nil || json.Unmarshal([]byte(out), &st) != nil || st.State != ipc.TailscaleOff {
		t.Errorf("status --json = %q, %v", out, err)
	}
	for _, args := range [][]string{{"peers"}, {"add", "acmd-studio"}, {"logout", "-y"}} {
		_, err := run(t, "acmd", append([]string{"remote", "tailscale"}, args...)...)
		if ExitCode(err) != exitNotRunning || !strings.Contains(err.Error(), "turn it on") {
			t.Errorf("%v with the node off: %v", args, err)
		}
	}
}

func TestTailscaleOnSignsInAndListsPeers(t *testing.T) {
	control := tailnettest.Control(t, true)
	daemonEnv(t, func(p paths.Paths) {
		must(t, os.MkdirAll(p.ConfigDir, 0o700))
		must(t, os.WriteFile(p.Config(), []byte("[remote.tailscale]\nhostname = \"acmd-laptop\"\ncontrol_url = \""+
			control.HTTPTestServer.URL+"\"\n"), 0o600))
	})

	// Another of your machines: a node named acmd-studio, with no Hosting.
	studio := tailnet.New(tailnet.Options{Dir: filepath.Join(t.TempDir(), "studio")})
	t.Cleanup(studio.Close)
	studio.Apply(tailnet.Settings{Enabled: true, Hostname: "acmd-studio", ControlURL: control.HTTPTestServer.URL})
	signIn := func(status func() ipc.TailscaleStatus) {
		t.Helper()
		for deadline := time.Now().Add(30 * time.Second); time.Now().Before(deadline); time.Sleep(50 * time.Millisecond) {
			if st := status(); st.AuthURL != "" {
				if !control.CompleteAuth(st.AuthURL) {
					t.Error("signing in failed")
				}
				return
			}
		}
		t.Error("no sign-in link")
	}
	signIn(studio.Status)

	// `on` prints the link, and waits for you to sign in there.
	orig := tailscaleWait
	tailscaleWait = 30 * time.Second
	t.Cleanup(func() { tailscaleWait = orig })
	go signIn(func() ipc.TailscaleStatus {
		var st ipc.TailscaleStatus
		_ = call(ipc.OpTailscale, nil, &st)
		if st.AuthURL != "" {
			time.Sleep(time.Second) // after `on` shows it: it looks twice a second
		}
		return st
	})
	out, err := run(t, "acmd", "remote", "tailscale", "on")
	if err != nil || !strings.Contains(out, "Sign in to Tailscale, as the same account on each machine:\n  http") ||
		!strings.Contains(out, "Tailscale:   on, as acmd-laptop") || !strings.Contains(out, "Signed in:   user-") {
		t.Fatalf("on = %q, %v", out, err)
	}

	var list []ipc.TailscalePeer
	for deadline := time.Now().Add(30 * time.Second); len(list) == 0 && time.Now().Before(deadline); time.Sleep(100 * time.Millisecond) {
		out, err = run(t, "acmd", "remote", "tailscale", "peers", "--json")
		must(t, err)
		must(t, json.Unmarshal([]byte(out), &list))
	}
	if len(list) != 1 || list[0].Name != "acmd-studio" {
		t.Fatalf("peers = %+v", list)
	}
	out, err = run(t, "acmd", "remote", "tailscale", "peers")
	if err != nil || !strings.Contains(out, "acmd-studio  studio") || !strings.Contains(out, "acmd remote tailscale add acmd-studio") {
		t.Errorf("peers = %q, %v", out, err)
	}
	// It has no Hosting, so it can't be added.
	_, err = run(t, "acmd", "remote", "tailscale", "add", "acmd-studio", "--name", "studio")
	if ExitCode(err) != exitUnreachable || !strings.Contains(err.Error(), "is Hosting on there?") {
		t.Errorf("adding a machine with no Hosting: %v", err)
	}

	if out, err := run(t, "acmd", "remote", "tailscale", "logout", "-y"); err != nil {
		t.Errorf("logout = %q, %v", out, err)
	}
	out, err = run(t, "acmd", "remote", "tailscale", "off")
	if err != nil || !strings.Contains(out, "Tailscale:   off") {
		t.Errorf("off = %q, %v", out, err)
	}
}

// call runs one op on the test's daemon.
func call(op string, in, out any) error {
	p, err := paths.Default()
	if err != nil {
		return err
	}
	ctx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
	defer cancel()
	c, err := ipc.Dial(ctx, p.Socket(), ipc.Hello{Proto: ipc.Proto, Version: version.Get().Version})
	if err != nil {
		return err
	}
	defer c.Close()
	return c.Call(op, in, out)
}

func TestWriteTailscaleStatus(t *testing.T) {
	expiry := time.Date(2027, 6, 1, 12, 0, 0, 0, time.Local)
	for _, tc := range []struct {
		st   ipc.TailscaleStatus
		want []string
	}{
		{ipc.TailscaleStatus{State: ipc.TailscaleStarting, Name: "acmd-mac"}, []string{"Tailscale:   starting"}},
		{ipc.TailscaleStatus{State: ipc.TailscaleNeedsLogin, AuthURL: "https://login.tailscale.com/a/x"},
			[]string{"waiting for you to sign in, at:\n  https://login.tailscale.com/a/x"}},
		{ipc.TailscaleStatus{State: ipc.TailscaleNeedsLogin, Error: "signed in: waiting for an admin"},
			[]string{"waiting to sign in: signed in: waiting for an admin"}},
		{ipc.TailscaleStatus{State: ipc.TailscaleError, Error: "no state folder"}, []string{"can't start: no state folder"}},
		{ipc.TailscaleStatus{State: ipc.TailscaleRunning, Name: "acmd-mac", Login: "you@example.com", Tailnet: "example.com",
			DNSName: "acmd-mac.tail1.ts.net", Addresses: []string{"100.64.0.1"}, KeyExpiry: expiry},
			[]string{"on, as acmd-mac", "Signed in:   you@example.com (example.com)", "acmd-mac.tail1.ts.net (100.64.0.1)", "Key expires: 1 Jun 2027"}},
	} {
		var b bytes.Buffer
		writeTailscaleStatus(&b, tc.st)
		for _, w := range tc.want {
			if !strings.Contains(b.String(), w) {
				t.Errorf("%s: %q lacks %q", tc.st.State, b.String(), w)
			}
		}
	}
	var b bytes.Buffer
	writeTailscalePeers(&b, nil)
	if !strings.Contains(b.String(), "No other acmd on your tailnet") {
		t.Errorf("no peers: %q", b.String())
	}
	b.Reset()
	writeTailscalePeers(&b, []ipc.TailscalePeer{{Name: "acmd-studio", Machine: "studio", Address: "100.64.0.2", Online: true, Known: "studio"}})
	if !strings.Contains(b.String(), "acmd-studio  studio   100.64.0.2  yes     studio") {
		t.Errorf("a peer: %q", b.String())
	}
}
