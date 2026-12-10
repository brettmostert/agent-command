package peer

import (
	"encoding/binary"
	"net/netip"
	"unsafe"

	"golang.org/x/sys/windows"
)

var getExtendedTCPTable = windows.NewLazySystemDLL("iphlpapi.dll").NewProc("GetExtendedTcpTable")

// ownerPidConnections is TCP_TABLE_OWNER_PID_CONNECTIONS.
const ownerPidConnections = 4

// owner is the process of this user whose TCP socket goes from local to
// remote.
func owner(local, remote netip.AddrPort, _ int) (int, error) {
	family, row := uint32(windows.AF_INET), 24
	if local.Addr().Is6() {
		family, row = windows.AF_INET6, 56
	}
	table, err := tcpTable(family)
	if err != nil {
		return 0, err
	}
	if len(table) < 4 {
		return 0, ErrUnknown
	}
	n := int(binary.LittleEndian.Uint32(table))
	for i := 0; i < n && 4+(i+1)*row <= len(table); i++ {
		l, r, pid := tcpRow(table[4+i*row:], local.Addr().Is6())
		if l != local || r != remote {
			continue
		}
		if !mine(pid) {
			return 0, ErrUnknown
		}
		return int(pid), nil
	}
	return 0, ErrUnknown
}

// tcpRow reads a MIB_TCPROW_OWNER_PID, or a MIB_TCP6ROW_OWNER_PID.
func tcpRow(b []byte, v6 bool) (local, remote netip.AddrPort, pid uint32) {
	port := func(at int) uint16 { return binary.BigEndian.Uint16(b[at:]) }
	if v6 {
		return netip.AddrPortFrom(netip.AddrFrom16([16]byte(b[:16])), port(20)),
			netip.AddrPortFrom(netip.AddrFrom16([16]byte(b[24:40])), port(44)), binary.LittleEndian.Uint32(b[52:])
	}
	return netip.AddrPortFrom(netip.AddrFrom4([4]byte(b[4:8])), port(8)),
		netip.AddrPortFrom(netip.AddrFrom4([4]byte(b[12:16])), port(16)), binary.LittleEndian.Uint32(b[20:])
}

func tcpTable(family uint32) ([]byte, error) {
	size := uint32(32 * 1024)
	for {
		buf := make([]byte, size)
		code, _, _ := getExtendedTCPTable.Call(uintptr(unsafe.Pointer(&buf[0])), uintptr(unsafe.Pointer(&size)), 0,
			uintptr(family), ownerPidConnections, 0) // #nosec G103 -- the buffer the call fills
		switch windows.Errno(code) {
		case 0:
			return buf, nil
		case windows.ERROR_INSUFFICIENT_BUFFER:
			size += 4096 // it can grow before the next call
		default:
			return nil, windows.Errno(code)
		}
	}
}

// mine says whether a process runs as this user.
func mine(pid uint32) bool {
	h, err := windows.OpenProcess(windows.PROCESS_QUERY_LIMITED_INFORMATION, false, pid)
	if err != nil {
		return false
	}
	defer windows.CloseHandle(h) //nolint:errcheck // read-only handle
	var tok windows.Token
	if err := windows.OpenProcessToken(h, windows.TOKEN_QUERY, &tok); err != nil {
		return false
	}
	defer tok.Close()
	theirs, err := tok.GetTokenUser()
	if err != nil {
		return false
	}
	ours, err := windows.GetCurrentProcessToken().GetTokenUser()
	return err == nil && theirs.User.Sid.Equals(ours.User.Sid)
}
