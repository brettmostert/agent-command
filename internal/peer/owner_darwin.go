//go:build darwin

package peer

import (
	"encoding/binary"
	"net/netip"
	"syscall"
	"unsafe"

	"golang.org/x/sys/unix"
)

// libproc's calls (sys/proc_info.h), which say what sockets a process of
// yours has. Another user's processes refuse them, so a connection that isn't
// found is refused.
const (
	callPidInfo   = 2 // PROC_INFO_CALL_PIDINFO
	callPidFDInfo = 3 // PROC_INFO_CALL_PIDFDINFO

	pidListFDs      = 1 // PROC_PIDLISTFDS
	pidFDSocketInfo = 3 // PROC_PIDFDSOCKETINFO

	fdInfoSize   = 8 // struct proc_fdinfo
	fdTypeSocket = 2 // PROX_FDTYPE_SOCKET

	sockInfoTCP = 2 // SOCKINFO_TCP

	ipv4 = 1 // INI_IPV4
	ipv6 = 2 // INI_IPV6
)

// Where struct socket_fdinfo keeps what's read here.
const (
	offKind        = 256 // psi.soi_kind
	offForeignPort = 264 // psi.soi_proto.pri_in.insi_fport
	offLocalPort   = 268 // insi_lport
	offVersion     = 288 // insi_vflag
	offForeignAddr = 296 // insi_faddr
	offLocalAddr   = 312 // insi_laddr
	socketInfoSize = 792 // sizeof(struct socket_fdinfo)
)

// owner is the process of user uid whose TCP socket goes from local to remote.
func owner(local, remote netip.AddrPort, uid int) (int, error) {
	procs, err := unix.SysctlKinfoProcSlice("kern.proc.uid", uid)
	if err != nil {
		return 0, err
	}
	fds := make([]byte, 1024*fdInfoSize)
	// The newest first: a browser's network process is more likely young.
	for i := len(procs) - 1; i >= 0; i-- {
		pid := int(procs[i].Proc.P_pid)
		n := 0
		for {
			n = procInfo(callPidInfo, pid, pidListFDs, 0, fds)
			if n < len(fds) {
				break
			}
			fds = make([]byte, 2*len(fds)) // it may have more
		}
		for at := 0; at+fdInfoSize <= n; at += fdInfoSize {
			if binary.NativeEndian.Uint32(fds[at+4:]) == fdTypeSocket &&
				isConnection(pid, int(binary.NativeEndian.Uint32(fds[at:])), local, remote) {
				return pid, nil
			}
		}
	}
	return 0, ErrUnknown
}

func isConnection(pid, fd int, local, remote netip.AddrPort) bool {
	var b [socketInfoSize]byte
	if procInfo(callPidFDInfo, pid, pidFDSocketInfo, uint64(fd), b[:]) != len(b) { // #nosec G115 -- a file descriptor
		return false
	}
	if binary.NativeEndian.Uint32(b[offKind:]) != sockInfoTCP ||
		port(b[offLocalPort:]) != local.Port() || port(b[offForeignPort:]) != remote.Port() {
		return false
	}
	return address(b[offLocalAddr:], b[offVersion]) == local.Addr() && address(b[offForeignAddr:], b[offVersion]) == remote.Addr()
}

// port reads a port, which is in network order in an int.
func port(b []byte) uint16 { return binary.BigEndian.Uint16(b) }

// address reads an in4in6_addr (an IPv4 address after 12 bytes) or an in6_addr.
func address(b []byte, version byte) netip.Addr {
	if version&ipv4 != 0 {
		return netip.AddrFrom4([4]byte(b[12:16]))
	}
	if version&ipv6 != 0 {
		return netip.AddrFrom16([16]byte(b[:16])).Unmap()
	}
	return netip.Addr{}
}

// procInfo is proc_info(2), as libproc calls it: how many bytes it filled,
// 0 when it failed.
func procInfo(call, pid, flavor int, arg uint64, buf []byte) int {
	n, _, errno := syscall.Syscall6(syscall.SYS_PROC_INFO, uintptr(call), uintptr(pid), uintptr(flavor), uintptr(arg),
		uintptr(unsafe.Pointer(&buf[0])), uintptr(len(buf))) // #nosec G103 -- the buffer proc_info fills
	if errno != 0 {
		return 0
	}
	return int(n) // #nosec G115 -- at most len(buf)
}
