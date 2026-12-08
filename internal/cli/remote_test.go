package cli

import (
	"bytes"
	"context"
	"os"
	"strings"
	"testing"
	"time"

	"github.com/brettmostert/agent-command/internal/config"
	"github.com/brettmostert/agent-command/internal/paths"
)

// acmdErr runs acmd and returns its stdout and stderr.
func acmdErr(t *testing.T, args ...string) (string, string, error) {
	t.Helper()
	var out, errOut bytes.Buffer
	root := NewRootCmd("acmd", &out, &errOut)
	root.SetArgs(args)
	root.SetIn(strings.NewReader(""))
	err := root.ExecuteContext(context.Background())
	return out.String(), errOut.String(), err
}

func TestAgentRemoteControlCommand(t *testing.T) {
	file := daemonEnv(t).Config()
	load := func() config.Config {
		t.Helper()
		c, err := config.Load(file)
		must(t, err)
		return c
	}

	out, errOut, err := acmdErr(t, "agent-remote-control")
	must(t, err)
	if strings.TrimSpace(out) != "off" || errOut != "" {
		t.Fatalf("default: %q %q, want off", out, errOut)
	}

	out, _, err = acmdErr(t, "agent-remote-control", "on")
	must(t, err)
	if !load().AgentRemoteControl || !strings.Contains(out, "Agent Remote Control is on") {
		t.Fatalf("on wasn't saved: %q", out)
	}
	out, _, err = acmdErr(t, "agent-remote-control")
	must(t, err)
	if strings.TrimSpace(out) != "on" {
		t.Fatalf("after on: %q", out)
	}

	// Turning it off keeps the user's other settings and comments.
	b, err := os.ReadFile(file)
	must(t, err)
	must(t, os.WriteFile(file, append(b, []byte("# mine\n")...), 0o600))
	later := time.Now().Add(time.Minute)
	must(t, os.Chtimes(file, later, later))
	_, _, err = acmdErr(t, "agent-remote-control", "off")
	must(t, err)
	if load().AgentRemoteControl {
		t.Fatal("off wasn't saved")
	}
	b, err = os.ReadFile(file)
	must(t, err)
	if !strings.Contains(string(b), "# mine") || !strings.Contains(string(b), "[speech]") {
		t.Errorf("the rest of the file changed:\n%s", b)
	}

	if _, _, err := acmdErr(t, "agent-remote-control", "maybe"); err == nil {
		t.Error("maybe accepted")
	}
}

// The old name, acmd remote-control, is gone.
func TestRemoteControlIsUnknown(t *testing.T) {
	daemonEnv(t)
	if _, err := acmd(t, "remote-control"); err == nil || !strings.Contains(err.Error(), `unknown command "remote-control"`) {
		t.Errorf("acmd remote-control: %v", err)
	}
}

// A config.toml with only the old remote_control leaves Agent Remote Control
// off, and the old name isn't a setting any more.
func TestOldRemoteControlKeyIsIgnored(t *testing.T) {
	const old = "# mine\nremote_control = true\n"
	file := daemonEnv(t, func(p paths.Paths) {
		must(t, os.MkdirAll(p.ConfigDir, 0o700))
		must(t, os.WriteFile(p.Config(), []byte(old), 0o600))
	}).Config()

	if out := mustRun(t, "agent-remote-control"); strings.TrimSpace(out) != "off" {
		t.Fatalf("old key: %q, want off", out)
	}
	if _, err := acmd(t, "config", "set", "remote_control", "on"); err == nil {
		t.Error("acmd config set remote_control still works")
	}
	if b, _ := os.ReadFile(file); string(b) != old {
		t.Errorf("config.toml changed:\n%s", b)
	}
}

func TestRemoteIsRemoteSessions(t *testing.T) {
	root := NewRootCmd("acmd", &bytes.Buffer{}, &bytes.Buffer{})
	for _, c := range root.Commands() {
		if c.Name() == "remote" && !strings.HasPrefix(c.Short, "Remote sessions") {
			t.Errorf("acmd remote is for Remote sessions, not %q", c.Short)
		}
		// The help names the exit codes and links the guide in docs/.
		if c.Name() == "remote" && (!strings.Contains(c.Long, "8   Hosting is on") || !strings.Contains(c.Long, "docs/remote-sessions.md")) {
			t.Errorf("acmd remote --help should list the exit codes and link docs/remote-sessions.md:\n%s", c.Long)
		}
	}
}
