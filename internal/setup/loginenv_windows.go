//go:build windows

package setup

import (
	"os"
	"os/exec"
)

// DefaultShell resolves PowerShell 7 (pwsh.exe), then Windows PowerShell
// (powershell.exe), then COMSPEC (cmd.exe).
func DefaultShell() string {
	for _, name := range []string{"pwsh.exe", "powershell.exe"} {
		if p, err := exec.LookPath(name); err == nil {
			return p
		}
	}
	if comspec := os.Getenv("COMSPEC"); comspec != "" {
		return comspec
	}
	return `C:\Windows\System32\cmd.exe`
}
