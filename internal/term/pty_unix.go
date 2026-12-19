//go:build !windows

package term

import (
	"os"
	"os/exec"

	"github.com/creack/pty"
)

type unixPTY struct {
	ptmx *os.File
	cmd  *exec.Cmd
}

func startPTY(argv []string, dir string, env []string, ws winsize) (hostPTY, error) {
	cmd := exec.Command(argv[0], argv[1:]...) // #nosec G204 -- the user's own shell or agent
	cmd.Dir, cmd.Env = dir, env
	ptmx, err := pty.StartWithSize(cmd, &pty.Winsize{Rows: ws.Rows, Cols: ws.Cols})
	if err != nil {
		return nil, err
	}
	return &unixPTY{ptmx: ptmx, cmd: cmd}, nil
}

func (u *unixPTY) Read(p []byte) (int, error)  { return u.ptmx.Read(p) }
func (u *unixPTY) Write(p []byte) (int, error) { return u.ptmx.Write(p) }

func (u *unixPTY) Resize(ws winsize) error {
	return pty.Setsize(u.ptmx, &pty.Winsize{Rows: ws.Rows, Cols: ws.Cols})
}

func (u *unixPTY) Hangup(exited <-chan struct{}) {
	hangupGroup(u.cmd.Process, exited)
}

func (u *unixPTY) Wait() error {
	return u.cmd.Wait()
}

func (u *unixPTY) Front() (Front, bool) {
	if u.cmd.Process == nil {
		return Front{}, false
	}
	return front(u.ptmx, u.cmd.Process.Pid)
}

func (u *unixPTY) Close() error {
	return u.ptmx.Close()
}
