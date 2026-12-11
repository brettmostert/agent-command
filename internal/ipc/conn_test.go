package ipc

import (
	"bufio"
	"fmt"
	"net"
	"strings"
	"sync"
	"testing"
)

// The terminal UI reads a session's changes as it reads its list, on one
// connection: each call gets its own answer.
func TestCallsAtTheSameTimeGetTheirOwnAnswers(t *testing.T) {
	near, far := net.Pipe()
	t.Cleanup(func() { _ = near.Close() })
	go func() {
		defer func() { _ = far.Close() }()
		for r := bufio.NewReader(far); ; {
			var req Request
			if ReadJSON(r, &req) != nil || WriteJSON(far, Response{OK: true, Data: req.Data}) != nil {
				return
			}
		}
	}()
	c := &Conn{c: near, r: bufio.NewReader(near)}
	var wg sync.WaitGroup
	for i := range 50 {
		wg.Go(func() {
			want := fmt.Sprint(i, strings.Repeat("x", i*200))
			var got string
			if err := c.Call("echo", want, &got); err != nil || got != want {
				t.Errorf("call %d: %d bytes, %v", i, len(got), err)
			}
		})
	}
	wg.Wait()
}
