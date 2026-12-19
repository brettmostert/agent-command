//go:build !windows

package term

import (
	"context"
	"errors"
	"fmt"
	"net"
	"regexp"
	"sync/atomic"
	"testing"
	"time"
)

// sizedPane is an attached pane whose input and size the test sends.
type sizedPane struct {
	in     chan []byte
	size   chan [2]int
	out    *buf
	cancel context.CancelFunc
	done   chan error
}

func attachSized(t *testing.T, sock string, rows, cols int) *sizedPane {
	t.Helper()
	ctx, cancel := context.WithCancel(context.Background())
	p := &sizedPane{in: make(chan []byte, 8), size: make(chan [2]int, 1), out: &buf{}, cancel: cancel, done: make(chan error, 1)}
	go func() { p.done <- AttachMode(ctx, sock, ModeStream, p.in, p.size, rows, cols, p.out) }()
	t.Cleanup(p.detach)
	// The replay (the shell's prompt) says the server has the pane.
	waitFor(t, "the pane to attach", func() bool { return p.out.String() != "" })
	return p
}

func (p *sizedPane) detach() {
	if p.cancel == nil {
		return
	}
	p.cancel()
	p.cancel = nil
	if err := <-p.done; err != nil && !errors.Is(err, ErrEnded) {
		panic(err)
	}
}

var probes atomic.Int64

// ptySize asks the shell for its PTY's size, without attaching, and reads the
// answer from a pane's output.
func ptySize(t *testing.T, sock string, out *buf) string {
	t.Helper()
	n := probes.Add(1)
	if err := Send(sock, fmt.Appendf(nil, "echo q%d-$(stty size | tr ' ' x)\n", n)); err != nil {
		t.Fatal(err)
	}
	re := regexp.MustCompile(fmt.Sprintf(`q%d-(\d+x\d+)`, n))
	var got string
	waitFor(t, "the PTY's size", func() bool {
		m := re.FindStringSubmatch(out.String())
		if m != nil {
			got = m[1]
		}
		return m != nil
	})
	return got
}

// settle gives the server time to handle frames that have no answer.
func settle() { time.Sleep(200 * time.Millisecond) }

func wantSize(t *testing.T, sock string, out *buf, want string) {
	t.Helper()
	if got := ptySize(t, sock, out); got != want {
		t.Errorf("PTY size = %s, want %s", got, want)
	}
}

func TestTheLastPaneToAttachSetsTheSize(t *testing.T) {
	sock, _ := startServer(t)
	a := attachSized(t, sock, 24, 80)
	wantSize(t, sock, a.out, "24x80")
	attachSized(t, sock, 30, 100)
	wantSize(t, sock, a.out, "30x100")
}

func TestOnlyTheActivePaneResizesThePTY(t *testing.T) {
	sock, _ := startServer(t)
	a := attachSized(t, sock, 24, 80)
	b := attachSized(t, sock, 30, 100)
	wantSize(t, sock, a.out, "30x100")

	a.size <- [2]int{40, 120} // not active: its window changes, the PTY doesn't
	settle()
	wantSize(t, sock, a.out, "30x100")

	b.size <- [2]int{35, 110} // active
	settle()
	wantSize(t, sock, a.out, "35x110")
}

func TestTypingTakesTheSize(t *testing.T) {
	sock, _ := startServer(t)
	a := attachSized(t, sock, 24, 80)
	b := attachSized(t, sock, 30, 100)
	a.size <- [2]int{40, 120}
	settle()
	wantSize(t, sock, a.out, "30x100")

	a.in <- []byte("\n") // a types: the PTY takes the size it last asked for
	settle()
	wantSize(t, sock, a.out, "40x120")

	b.in <- []byte("\n")
	settle()
	wantSize(t, sock, a.out, "30x100")
}

func TestLosingFocusDoesNotTakeTheSize(t *testing.T) {
	sock, _ := startServer(t)
	a := attachSized(t, sock, 24, 80)
	attachSized(t, sock, 30, 100)
	a.in <- []byte("\x1b[O") // focus lost
	settle()
	// A shell without line editing (dash) keeps the report on its line:
	// clear it (Ctrl+U) before asking.
	if err := Send(sock, []byte{0x15}); err != nil {
		t.Fatal(err)
	}
	settle() // each Send is its own connection: let this one land first
	wantSize(t, sock, a.out, "30x100")
}

// Closing the window in use gives the terminal back to the one used before.
func TestThePaneUsedBeforeTakesOverWhenTheActiveOneDetaches(t *testing.T) {
	sock, _ := startServer(t)
	a := attachSized(t, sock, 24, 80)
	b := attachSized(t, sock, 30, 100)
	c := attachSized(t, sock, 40, 120)
	b.in <- []byte("\x1b[I") // b, then c, then b was used last
	settle()
	wantSize(t, sock, a.out, "30x100")
	b.detach()
	settle()
	wantSize(t, sock, a.out, "40x120")
	c.detach()
	settle()
	wantSize(t, sock, a.out, "24x80")

	a.size <- [2]int{20, 70} // a is active again: its resizes count
	settle()
	wantSize(t, sock, a.out, "20x70")
}

func TestTheSizeStaysWhenTheLastPaneDetaches(t *testing.T) {
	sock, _ := startServer(t)
	a := attachSized(t, sock, 24, 80)
	b := attachSized(t, sock, 30, 100)
	a.detach()
	settle() // a is gone before b goes
	b.detach()
	settle()
	probe := attachSized(t, sock, 0, 0) // attaches without taking the size
	wantSize(t, sock, probe.out, "30x100")
}

func TestAttachingWithoutASizeDoesNotTakeIt(t *testing.T) {
	sock, _ := startServer(t)
	a := attachSized(t, sock, 24, 80)
	// As the Remote proxy attaches again after its connection dropped: no
	// size in the attach, then the pane's size as a resize.
	c, err := net.Dial("unix", sock)
	if err != nil {
		t.Fatal(err)
	}
	defer c.Close()
	if err := writeFrame(c, frameAttach, attachPayload(0, 0, ModeStream)); err != nil {
		t.Fatal(err)
	}
	if err := writeFrame(c, frameResize, resizePayload(50, 150)); err != nil {
		t.Fatal(err)
	}
	settle()
	wantSize(t, sock, a.out, "24x80")

	if err := writeFrame(c, frameInput, []byte("\n")); err != nil { // until it types
		t.Fatal(err)
	}
	settle()
	wantSize(t, sock, a.out, "50x150")
}

func TestAZeroResizeIsIgnored(t *testing.T) {
	sock, _ := startServer(t)
	a := attachSized(t, sock, 24, 80)
	a.size <- [2]int{0, 0}
	settle()
	wantSize(t, sock, a.out, "24x80")
}
