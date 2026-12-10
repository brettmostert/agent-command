//go:build !darwin && !linux && !windows

package peer

import "net/netip"

// owner isn't known here, so every connection is refused.
func owner(netip.AddrPort, netip.AddrPort, int) (int, error) { return 0, ErrUnknown }
