package ipc

import "time"

// Tailscale: acmd's own node on a tailnet ([remote.tailscale]). Hosting
// listens there too, a client of the same Tailscale user gets in without a
// request, and your other acmds on the tailnet can be added as hosts.
const (
	OpTailscale        = "remote.tailscale"        // → TailscaleStatus
	OpTailscaleEnable  = "remote.tailscale.enable" // turns the node on or off (RemoteRef.Enabled) → TailscaleStatus
	OpTailscaleLogout  = "remote.tailscale.logout" // signs the node out of its tailnet → TailscaleStatus
	OpTailscalePeers   = "remote.tailscale.peers"  // your other acmds on the tailnet → []TailscalePeer
	OpTailscaleAddPeer = "remote.tailscale.add"    // adds one as a known host (TailscaleAdd) → RemoteHost
)

// Tailscale node states (TailscaleStatus.State).
const (
	TailscaleOff        = "off"         // turned off
	TailscaleStarting   = "starting"    // starting, or reaching the coordination server
	TailscaleNeedsLogin = "needs_login" // waiting for you to sign in at AuthURL
	TailscaleRunning    = "running"     // on the tailnet
	TailscaleError      = "error"       // it couldn't start: Error says why
)

// TailscaleStatus is acmd's tailnet node.
type TailscaleStatus struct {
	Enabled bool   `json:"enabled"`
	State   string `json:"state"` // Tailscale*
	// AuthURL is where to sign in, while State is needs_login.
	AuthURL string `json:"auth_url,omitempty"`
	// Login is the Tailscale account the node is signed in as. Your other
	// machines must sign in as the same one to find each other.
	Login   string `json:"login,omitempty"`
	Tailnet string `json:"tailnet,omitempty"`
	// Name is the node's name on the tailnet, and DNSName its MagicDNS name.
	Name      string   `json:"name,omitempty"`
	DNSName   string   `json:"dns_name,omitempty"`
	Addresses []string `json:"addresses,omitempty"`
	// KeyExpiry is when the node must sign in again: zero when its key
	// doesn't expire.
	KeyExpiry time.Time `json:"key_expiry,omitzero"`
	Error     string    `json:"error,omitempty"`
}

// TailscalePeer is another acmd on your tailnet, signed in as the same
// Tailscale user.
type TailscalePeer struct {
	// Name is its node's name on the tailnet ("acmd-studio"), and Machine
	// that name without "acmd-".
	Name    string `json:"name"`
	Machine string `json:"machine"`
	DNSName string `json:"dns_name,omitempty"`
	Address string `json:"address,omitempty"` // its tailnet IP
	OS      string `json:"os,omitempty"`
	Online  bool   `json:"online"`
	// Known is the name of the known host it was added as here, if it was.
	Known string `json:"known,omitempty"`
}

// TailscaleAdd adds a peer (TailscalePeer.Name) as a known host, under Name
// (its machine's name when ""). Its fingerprint is pinned from the
// tailnet, after Tailscale confirms the node is yours.
type TailscaleAdd struct {
	Peer string `json:"peer"`
	Name string `json:"name,omitempty"`
}
