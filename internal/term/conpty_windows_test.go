//go:build windows

package term

import (
	"bytes"
	"context"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"
)

type syncBuf struct {
	mu  sync.Mutex
	buf bytes.Buffer
}

func (s *syncBuf) Write(p []byte) (int, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.buf.Write(p)
}

func (s *syncBuf) String() string {
	s.mu.Lock()
	defer s.mu.Unlock()
	return s.buf.String()
}

func waitUntil(t *testing.T, what string, timeout time.Duration, cond func() bool) {
	t.Helper()
	deadline := time.Now().Add(timeout)
	for time.Now().Before(deadline) {
		if cond() {
			return
		}
		time.Sleep(50 * time.Millisecond)
	}
	t.Fatalf("timed out waiting for %s", what)
}

func TestConPTYHostRoundTripAndKill(t *testing.T) {
	dir := t.TempDir()
	sock := filepath.Join(dir, "h.sock")
	comspec := os.Getenv("COMSPEC")
	if comspec == "" {
		comspec = `C:\Windows\System32\cmd.exe`
	}

	ready := make(chan struct{})
	s := &Server{
		Socket: sock,
		Shell:  []string{comspec},
		Dir:    dir,
		Env:    os.Environ(),
		Ready:  func() { close(ready) },
	}
	ctx, cancel := context.WithCancel(context.Background())
	served := make(chan error, 1)
	go func() { served <- s.Serve(ctx) }()
	waited := false
	waitServed := func() error {
		if waited {
			return nil
		}
		waited = true
		select {
		case err := <-served:
			return err
		case <-time.After(10 * time.Second):
			t.Fatalf("timed out waiting for ConPTY server to stop")
			return nil
		}
	}
	t.Cleanup(func() {
		cancel()
		if err := waitServed(); err != nil {
			t.Errorf("serve: %v", err)
		}
	})
	<-ready

	if !Running(sock) {
		t.Fatal("expected ConPTY server to report Running")
	}

	// Verify Send + ScreenText capture output from ConPTY.
	if err := Send(sock, []byte("echo acmd-conpty-ok\r\n")); err != nil {
		t.Fatalf("Send: %v", err)
	}
	waitUntil(t, "ConPTY output in ScreenText", 10*time.Second, func() bool {
		txt, err := ScreenText(sock)
		return err == nil && strings.Contains(txt, "acmd-conpty-ok")
	})

	// Verify Foreground reports the shell at prompt. A busy machine can take
	// longer than one question waits.
	waitUntil(t, "the shell in Foreground", 10*time.Second, func() bool {
		f, ok := Foreground(sock)
		return ok && f.Shell
	})

	// Verify AttachMode + resize stream receives replay and live output cleanly.
	aCtx, aCancel := context.WithCancel(context.Background())
	inCh := make(chan []byte, 4)
	szCh := make(chan [2]int, 4)
	var out syncBuf
	attachDone := make(chan error, 1)
	go func() {
		attachDone <- AttachMode(aCtx, sock, ModeStream, inCh, szCh, 30, 100, &out)
	}()
	szCh <- [2]int{32, 110}
	inCh <- []byte("echo acmd-attach-live\r\n")
	waitUntil(t, "live output on attached client", 10*time.Second, func() bool {
		return strings.Contains(out.String(), "acmd-attach-live")
	})
	aCancel()
	if err := <-attachDone; err != nil {
		t.Fatalf("AttachMode: %v", err)
	}

	// Verify Kill terminates the ConPTY process tree cleanly.
	if err := Kill(sock); err != nil {
		t.Fatalf("Kill: %v", err)
	}
	if err := waitServed(); err != nil {
		t.Fatalf("Serve after Kill: %v", err)
	}
}

func TestConPTYBatchShim(t *testing.T) {
	dir := t.TempDir()
	shim := filepath.Join(dir, "hello.cmd")
	if err := os.WriteFile(shim, []byte("@echo off\r\necho acmd-batch-shim-ok\r\n"), 0o600); err != nil {
		t.Fatal(err)
	}
	sock := filepath.Join(dir, "b.sock")
	ready := make(chan struct{})
	s := &Server{
		Socket: sock,
		Shell:  []string{shim},
		Dir:    dir,
		Env:    os.Environ(),
		Ready:  func() { close(ready) },
	}
	ctx, cancel := context.WithTimeout(context.Background(), 15*time.Second)
	defer cancel()
	done := make(chan error, 1)
	go func() { done <- s.Serve(ctx) }()
	<-ready

	select {
	case err := <-done:
		if err != nil {
			t.Fatalf("batch shim Serve: %v", err)
		}
	case <-ctx.Done():
		t.Fatal("batch shim ConPTY did not exit")
	}
}
