package peer

import (
	"encoding/hex"
	"net/netip"
	"slices"
	"strconv"
	"strings"
)

// findSocket finds the socket from local to remote in Linux's /proc/net/tcp
// or tcp6: its user and its inode.
func findSocket(table string, local, remote netip.AddrPort) (uid int, inode string, ok bool) {
	for _, line := range strings.Split(table, "\n") {
		f := strings.Fields(line)
		if len(f) < 10 {
			continue
		}
		if l, ok := procAddr(f[1]); !ok || l != local {
			continue
		}
		if r, ok := procAddr(f[2]); !ok || r != remote {
			continue
		}
		uid, err := strconv.Atoi(f[7])
		// Inode 0: the socket is closed, and only its last packets are left.
		if err != nil || f[9] == "0" {
			continue
		}
		return uid, f[9], true
	}
	return 0, "", false
}

// procAddr reads an address such as 0100007F:1D0A: each 32-bit word of it is
// in the machine's order (little-endian on everything acmd is built for), the
// port is not.
func procAddr(s string) (netip.AddrPort, bool) {
	a, p, _ := strings.Cut(s, ":")
	b, err := hex.DecodeString(a)
	port, perr := strconv.ParseUint(p, 16, 16)
	if err != nil || perr != nil || len(b)%4 != 0 {
		return netip.AddrPort{}, false
	}
	for i := 0; i < len(b); i += 4 {
		slices.Reverse(b[i : i+4])
	}
	addr, ok := netip.AddrFromSlice(b)
	return netip.AddrPortFrom(addr.Unmap(), uint16(port)), ok
}
