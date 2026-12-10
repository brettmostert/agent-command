package peer

import (
	"errors"
	"fmt"
	"net"
	"net/netip"
	"os"
)

// ErrUnknown: no process of this user was found on the other end of a
// loopback connection. It's another user's, or the system doesn't say.
var ErrUnknown = errors.New("the connection isn't from a program of yours, or its owner can't be told")

// Loopback is the process on the other end of a TCP connection made to this
// machine from this machine, when it belongs to the user acmd runs as. A
// connection it can't place is refused with an error: TCP has no peer
// credentials, so the owner is looked up in the system's table of sockets.
func Loopback(c net.Conn) (pid int, err error) {
	return loopback(c.LocalAddr(), c.RemoteAddr(), os.Getuid())
}

func loopback(local, remote net.Addr, want int) (int, error) {
	here, err := addrPort(local)
	if err != nil {
		return 0, err
	}
	there, err := addrPort(remote)
	if err != nil {
		return 0, err
	}
	if !here.Addr().IsLoopback() || !there.Addr().IsLoopback() {
		return 0, fmt.Errorf("%s isn't this machine", there)
	}
	// The other end's socket is the mirror of this one.
	return owner(there, here, want)
}

func addrPort(a net.Addr) (netip.AddrPort, error) {
	t, ok := a.(*net.TCPAddr)
	if !ok {
		return netip.AddrPort{}, errors.New("not a TCP connection")
	}
	ap := t.AddrPort()
	// A zone names the interface, and ::ffff:127.0.0.1 is 127.0.0.1.
	return netip.AddrPortFrom(ap.Addr().Unmap().WithZone(""), ap.Port()), nil
}
