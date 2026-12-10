package peer

import (
	"errors"
	"net"
	"net/netip"
	"os"
	"testing"
)

// tcpPair is both ends of a loopback connection: the server's and the client's.
func tcpPair(t *testing.T, addr string) (server, client net.Conn) {
	t.Helper()
	ln, err := net.Listen("tcp", addr)
	if err != nil {
		t.Skipf("no %s here: %v", addr, err)
	}
	defer ln.Close()
	client, err = net.Dial("tcp", ln.Addr().String())
	if err != nil {
		t.Fatal(err)
	}
	server, err = ln.Accept()
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { client.Close(); server.Close() })
	return server, client
}

func TestLoopbackFindsTheProcess(t *testing.T) {
	for _, addr := range []string{"127.0.0.1:0", "[::1]:0"} {
		t.Run(addr, func(t *testing.T) {
			server, _ := tcpPair(t, addr)
			pid, err := Loopback(server)
			if err != nil || pid != os.Getpid() {
				t.Errorf("Loopback = %d, %v; want this process, %d", pid, err, os.Getpid())
			}
		})
	}
}

func TestLoopbackRefusesWhatItCannotPlace(t *testing.T) {
	server, client := tcpPair(t, "127.0.0.1:0")
	if _, err := loopback(server.LocalAddr(), &net.TCPAddr{IP: net.IPv4(127, 0, 0, 1), Port: 1}, os.Getuid()); !errors.Is(err, ErrUnknown) {
		t.Errorf("a connection no one has: %v", err)
	}
	if _, err := loopback(server.LocalAddr(), &net.TCPAddr{IP: net.IPv4(192, 168, 1, 9), Port: 4000}, os.Getuid()); err == nil {
		t.Error("another machine's connection got in")
	}
	// The same ports, on another loopback address: someone else's.
	port := client.LocalAddr().(*net.TCPAddr).Port
	if _, err := loopback(server.LocalAddr(), &net.TCPAddr{IP: net.IPv6loopback, Port: port}, os.Getuid()); !errors.Is(err, ErrUnknown) {
		t.Errorf("the same port on another address: %v", err)
	}
	if _, err := Loopback(&net.UnixConn{}); err == nil {
		t.Error("a unix socket got in")
	}
}

// A table as Linux has it: this user's socket, another user's, and a closed one.
const procNetTCP = `  sl  local_address rem_address   st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 0100007F:1D0A 00000000:0000 0A 00000000:00000000 00:00000000 00000000  1000        0 31000 1 0000000000000000 100 0 0 10 0
   1: 0100007F:C350 0100007F:1D0A 01 00000000:00000000 00:00000000 00000000  1000        0 31001 1 0000000000000000 20 4 30 10 -1
   2: 0100007F:C351 0100007F:1D0A 01 00000000:00000000 00:00000000 00000000  1001        0 31002 1 0000000000000000 20 4 30 10 -1
   3: 0100007F:C352 0100007F:1D0A 06 00000000:00000000 03:00000000 00000000     0        0 0 3 0000000000000000
   bad line
`

const procNetTCP6 = `  sl  local_address                         remote_address                        st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode
   0: 00000000000000000000000001000000:C353 00000000000000000000000001000000:1D0A 01 00000000:00000000 00:00000000 00000000  1000        0 31003 1 0000000000000000 20 4 30 10 -1
   1: 0000000000000000FFFF00000100007F:C354 0000000000000000FFFF00000100007F:1D0A 01 00000000:00000000 00:00000000 00000000  1000        0 31004 1 0000000000000000 20 4 30 10 -1
`

func TestFindSocket(t *testing.T) {
	v4, v6 := "127.0.0.1", "::1"
	for _, c := range []struct {
		table, addr string
		port        uint16
		uid         int
		inode       string
	}{
		{procNetTCP, v4, 50000, 1000, "31001"},
		{procNetTCP, v4, 50001, 1001, "31002"},
		{procNetTCP, v4, 50002, 0, ""}, // closed
		{procNetTCP, v4, 50009, 0, ""},
		{procNetTCP6, v6, 50003, 1000, "31003"},
		{procNetTCP6, v4, 50004, 1000, "31004"}, // an IPv4 connection from an IPv6 socket
	} {
		a := netip.MustParseAddr(c.addr)
		uid, inode, ok := findSocket(c.table, netip.AddrPortFrom(a, c.port), netip.AddrPortFrom(a, 7434))
		if uid != c.uid || inode != c.inode || ok != (c.inode != "") {
			t.Errorf("port %d: uid %d, inode %q, %v", c.port, uid, inode, ok)
		}
	}
}

func BenchmarkLoopback(b *testing.B) {
	ln, _ := net.Listen("tcp", "127.0.0.1:0")
	defer ln.Close()
	c, _ := net.Dial("tcp", ln.Addr().String())
	defer c.Close()
	s, _ := ln.Accept()
	defer s.Close()
	for b.Loop() {
		if _, err := Loopback(s); err != nil {
			b.Fatal(err)
		}
	}
}
