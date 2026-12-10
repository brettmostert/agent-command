package wire

import (
	"net"
	"testing"
)

// addrless is a connection that no longer says where it's from.
type addrless struct{ net.Conn }

func (addrless) RemoteAddr() net.Addr { return nil }

func TestAddrOf(t *testing.T) {
	a, b := net.Pipe()
	defer a.Close()
	defer b.Close()
	if got := AddrOf(a); got != "pipe" {
		t.Errorf("a pipe: %q", got)
	}
	if got := AddrOf(addrless{a}); got != "unknown" {
		t.Errorf("no address: %q", got)
	}
}
