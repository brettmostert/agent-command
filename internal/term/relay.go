package term

import (
	"io"
	"net"
	"sync"
	"sync/atomic"
	"time"
)

// RelayQueue is how much of a terminal's output may wait for a relay's client.
const RelayQueue = 4 << 20

// relayWriteTimeout is how long a relay's client may take nothing.
const relayWriteTimeout = 30 * time.Second

// RelayClient is a relay's client: a Remote host's stream, or a web page's
// WebSocket.
type RelayClient interface {
	io.ReadWriteCloser
	SetWriteDeadline(t time.Time) error
}

// Relay carries a client that isn't on this machine's sockets to a terminal,
// byte for byte: the client speaks this package's protocol.
//
// The terminal drops a pane that stops reading, and this client reads over a
// network or in a browser, so the relay reads the terminal at once into a
// queue of its own: a slow client doesn't slow the session down. When the
// queue overflows, or the client takes nothing for relayWriteTimeout, the
// relay ends; the client attaches again and gets the screen as it is then.
type Relay struct {
	client   RelayClient
	terminal net.Conn
	limit    int
	once     sync.Once
	done     chan struct{}
	ended    atomic.Bool
}

// NewRelay is a relay between client and terminal, with at most limit bytes
// waiting. Run starts it.
func NewRelay(client RelayClient, terminal net.Conn, limit int) *Relay {
	return &Relay{client: client, terminal: terminal, limit: limit, done: make(chan struct{})}
}

// Close ends the relay: both ends close.
func (r *Relay) Close() error {
	r.once.Do(func() {
		close(r.done)
		_ = r.terminal.Close()
		_ = r.client.Close()
	})
	return nil
}

// Done is closed when the relay ends.
func (r *Relay) Done() <-chan struct{} { return r.done }

// Ended says the terminal closed the connection, rather than the client or
// the relay: its session's program has ended.
func (r *Relay) Ended() bool { return r.ended.Load() }

// Run relays until either side ends. What the terminal wrote last is sent
// before the client's end closes.
func (r *Relay) Run() {
	var wg sync.WaitGroup
	q := &relayBuffer{limit: r.limit, ready: make(chan struct{}, 1)}
	// The client's frames, to the terminal.
	wg.Go(func() {
		_, _ = io.Copy(r.terminal, r.client)
		_ = r.Close()
	})
	// The terminal's output, into the queue at once.
	wg.Go(func() {
		defer q.end()
		for {
			b := make([]byte, 32<<10)
			n, err := r.terminal.Read(b)
			if n > 0 && !q.push(b[:n]) {
				_ = r.Close() // the client is too far behind
				return
			}
			if err != nil {
				select {
				case <-r.done:
				default:
					r.ended.Store(true)
				}
				return
			}
		}
	})
	// The queue, to the client.
	wg.Go(func() {
		defer r.Close()
		for {
			chunks, ended := q.take()
			for _, b := range chunks {
				_ = r.client.SetWriteDeadline(time.Now().Add(relayWriteTimeout))
				if _, err := r.client.Write(b); err != nil {
					return
				}
			}
			if ended {
				return
			}
			if len(chunks) == 0 {
				select {
				case <-q.ready:
				case <-r.done:
					return
				}
			}
		}
	})
	wg.Wait()
}

// relayBuffer is output waiting for a client, at most limit bytes.
type relayBuffer struct {
	limit  int
	mu     sync.Mutex
	chunks [][]byte
	size   int
	ended  bool
	ready  chan struct{} // there's something to take
}

// push adds b, or says the queue is full.
func (q *relayBuffer) push(b []byte) bool {
	q.mu.Lock()
	defer q.mu.Unlock()
	if q.size+len(b) > q.limit {
		return false
	}
	q.chunks, q.size = append(q.chunks, b), q.size+len(b)
	q.signal()
	return true
}

// end says nothing more comes.
func (q *relayBuffer) end() {
	q.mu.Lock()
	defer q.mu.Unlock()
	q.ended = true
	q.signal()
}

func (q *relayBuffer) signal() {
	select {
	case q.ready <- struct{}{}:
	default:
	}
}

// take is everything queued, and whether that's the last of it.
func (q *relayBuffer) take() ([][]byte, bool) {
	q.mu.Lock()
	defer q.mu.Unlock()
	chunks := q.chunks
	q.chunks, q.size = nil, 0
	return chunks, q.ended
}
