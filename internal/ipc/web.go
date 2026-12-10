package ipc

import "encoding/json"

// The web UI: the daemon serves it on localhost (internal/web), and its page
// uses the daemon over a WebSocket that carries the socket's own requests,
// replies and events.

// OpWebStatus returns the web UI's state → WebStatus. The web.* settings turn
// it on and choose its port (config.set).
const OpWebStatus = "web.status"

// WebStatus is the web UI: whether it's on, where it listens, and why not.
type WebStatus struct {
	Enabled   bool `json:"enabled"`
	Listening bool `json:"listening"`
	Port      int  `json:"port"`
	// URL is the page's address, while it listens.
	URL   string `json:"url,omitempty"`
	Error string `json:"error,omitempty"` // why it isn't listening
}

// HealthWebPort: the web UI is on, but can't listen.
const HealthWebPort = "web.not_listening"

// WebRequest is a request on the web UI's WebSocket: the socket's own, with
// an id for its reply, as several can be in flight at once.
type WebRequest struct {
	ID int64 `json:"id"`
	Request
}

// WebMessage is what the daemon sends on it: the reply to request ID, or,
// for a subscribe that got its OK reply, its next event.
type WebMessage struct {
	ID    int64           `json:"id"`
	OK    bool            `json:"ok"`
	Error string          `json:"error,omitempty"`
	Code  string          `json:"code,omitempty"`
	Data  json.RawMessage `json:"data,omitempty"`
	Event *Event          `json:"event,omitempty"`
}
