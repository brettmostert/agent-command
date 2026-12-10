// Package tailnettest runs a Tailscale coordination server of Tailscale's
// own, with its relay, on this machine, for tests that start real tailnet
// nodes.
package tailnettest

import (
	"net/http/httptest"
	"testing"

	"tailscale.com/net/netns"
	"tailscale.com/tailcfg"
	"tailscale.com/tstest/integration"
	"tailscale.com/tstest/integration/testcontrol"
	"tailscale.com/types/logger"
)

// Control starts a coordination server that makes each node sign in at the
// URL it shows (Control.CompleteAuth signs it in). With sameUser, every node
// that signs in is the same Tailscale user; otherwise each is a user of its
// own. It's skipped with -short.
func Control(t *testing.T, sameUser bool) *testcontrol.Server {
	t.Helper()
	if testing.Short() {
		t.Skip("starts Tailscale nodes")
	}
	netns.SetEnabled(false)
	t.Cleanup(func() { netns.SetEnabled(true) })
	c := &testcontrol.Server{
		DERPMap:          integration.RunDERPAndSTUN(t, logger.Discard, "127.0.0.1"),
		DNSConfig:        &tailcfg.DNSConfig{Proxied: true},
		MagicDNSDomain:   "tail-scale.ts.net",
		RequireAuth:      true,
		AllNodesSameUser: sameUser,
		Logf:             logger.Discard,
	}
	c.HTTPTestServer = httptest.NewUnstartedServer(c)
	c.HTTPTestServer.Start()
	t.Cleanup(c.HTTPTestServer.Close)
	return c
}
