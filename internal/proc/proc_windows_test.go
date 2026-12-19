//go:build windows

package proc

import (
	"os"
	"strings"
	"testing"
)

func TestLookupCurrentProcessWindows(t *testing.T) {
	pid := os.Getpid()
	p, err := Lookup(pid)
	if err != nil {
		t.Fatalf("Lookup(%d): %v", pid, err)
	}
	if p.Pid != pid {
		t.Errorf("Pid = %d, want %d", p.Pid, pid)
	}
	if p.PPid <= 0 {
		t.Errorf("PPid = %d, want > 0", p.PPid)
	}
	if !strings.HasSuffix(strings.ToLower(p.Comm), ".exe") {
		t.Errorf("Comm = %q, want *.exe", p.Comm)
	}
	if len(p.Args) == 0 {
		t.Errorf("Args is empty")
	}
	if _, err := Lookup(0); err == nil {
		t.Error("Lookup(0) succeeded, want error")
	}
}
