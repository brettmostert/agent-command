//go:build linux

package peer

import (
	"net/netip"
	"os"
	"path/filepath"
	"strconv"
	"strings"
)

// owner is the process of user uid whose TCP socket goes from local to
// remote. The pid is 0 when the socket is the user's but its process hides
// its files, as sshd's does.
func owner(local, remote netip.AddrPort, uid int) (int, error) {
	for _, table := range []string{"/proc/net/tcp", "/proc/net/tcp6"} {
		b, err := os.ReadFile(table) // #nosec G304 -- one of the two above
		if err != nil {
			continue // no IPv6
		}
		if got, inode, ok := findSocket(string(b), local, remote); ok {
			if got != uid {
				return 0, ErrUnknown
			}
			return holder(inode), nil
		}
	}
	return 0, ErrUnknown
}

// holder is the process that has the socket open, 0 when none says so.
func holder(inode string) int {
	want := "socket:[" + inode + "]"
	fds, _ := filepath.Glob("/proc/[0-9]*/fd/*")
	for _, fd := range fds {
		if to, err := os.Readlink(fd); err == nil && to == want {
			pid, _ := strconv.Atoi(strings.Split(fd, "/")[2])
			return pid
		}
	}
	return 0
}
