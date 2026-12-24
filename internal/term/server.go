package term

import (
	"context"
	"encoding/binary"
	"encoding/json"
	"io"
	"net"
	"os"
	"sync"
	"time"

	"github.com/brettmostert/agent-command/internal/peer"
)

type winsize struct {
	Rows uint16
	Cols uint16
}

type hostPTY interface {
	Read([]byte) (int, error)
	Write([]byte) (int, error)
	Resize(winsize) error
	Hangup(exited <-chan struct{})
	Wait() error
	Front() (Front, bool)
	Close() error
}

const (
	initialRows, initialCols = 24, 80

	clientWriteTimeout = 2 * time.Second
	replayWriteTimeout = 10 * time.Second

	// clientQueue is how many chunks of output a client may fall behind by
	// before the program waits for it, as it would for a slow terminal.
	clientQueue = 64
)

// Server runs one session's shell.
type Server struct {
	Socket string   // unix socket to listen on
	Shell  []string // argv of the shell, absolute path first
	Dir    string   // its working folder
	Env    []string // its environment
	Keep   int      // output to keep for replay (0 = Keep)
	// Ready is called once the socket listens; Ended once the shell is
	// gone (both may be nil).
	Ready, Ended func()
}

// Serve runs the shell until it exits, the terminal is ended ('k'), or
// ctx ends (then the shell is hung up too). It removes its socket.
func (s *Server) Serve(ctx context.Context) error {
	if s.Keep == 0 {
		s.Keep = Keep
	}
	_ = os.Remove(s.Socket) // stale: the caller made sure no server runs
	ln, err := net.Listen("unix", s.Socket)
	if err != nil {
		return err
	}
	defer os.Remove(s.Socket)
	defer ln.Close()
	// Like the daemon's socket: the folder is 0700 already, and a 'w' frame
	// here types into the session's shell.
	if err := os.Chmod(s.Socket, 0o600); err != nil {
		return err
	}

	pt, err := startPTY(s.Shell, s.Dir, s.Env, winsize{Rows: initialRows, Cols: initialCols})
	if err != nil {
		return err
	}
	defer pt.Close()
	exited := make(chan struct{})
	go func() { _ = pt.Wait(); close(exited) }()
	var hangupOnce sync.Once
	hangup := func() { hangupOnce.Do(func() { pt.Hangup(exited) }) }
	if s.Ready != nil {
		s.Ready()
	}

	// Answers to the program's terminal queries go through a goroutine: the
	// PTY can block while the program waits for us to read its output.
	answers := make(chan []byte, 64)
	go func() {
		for {
			select {
			case b := <-answers:
				_, _ = pt.Write(b)
			case <-exited:
				return
			}
		}
	}()

	st := &serverState{
		pty:     pt,
		clients: map[net.Conn]*client{},
		size:    winsize{Rows: initialRows, Cols: initialCols},
	}
	st.screen = newScreen(initialRows, initialCols, s.Keep, func(b []byte) {
		// While attached, the client's terminal answers. Called with mu held.
		if len(st.clients) > 0 {
			return
		}
		select {
		case answers <- b:
		default:
		}
	})

	output := make(chan struct{})
	go func() { // the shell's output: keep it, pass it on
		defer close(output)
		buf := make([]byte, 32<<10)
		for {
			n, err := pt.Read(buf)
			if n > 0 {
				st.output(buf[:n])
			}
			if err != nil {
				return
			}
		}
	}()

	attaches := make(chan attachRequest)
	go func() {
		for {
			c, err := ln.Accept()
			if err != nil {
				return
			}
			go func() { // only an attach becomes a client
				if peer.Check(c) != nil { // another user
					_ = c.Close()
					return
				}
				_ = c.SetReadDeadline(time.Now().Add(5 * time.Second))
				typ, p, err := readFrame(c)
				_ = c.SetReadDeadline(time.Time{})
				switch {
				case err == nil && typ == frameAttach && !HasMode(attachMode(p)):
					_ = c.Close() // a mode it doesn't have: the client asked first (CheckMode)
				case err == nil && typ == frameAttach:
					attaches <- attachRequest{conn: c, rows: attachSize(p, 2), cols: attachSize(p, 4)}
				case err == nil && typ == frameMode:
					b, _ := json.Marshal(modeReply{OK: HasMode(string(p))})
					_, _ = c.Write(b)
					_ = c.Close()
				case err == nil && typ == frameWrite:
					st.mu.Lock()
					st.typed = time.Now()
					st.mu.Unlock()
					_, _ = pt.Write(p)
					_ = c.Close()
				case err == nil && typ == frameText:
					_, _ = c.Write([]byte(st.text()))
					_ = c.Close()
				case err == nil && typ == frameAgent:
					st.mu.Lock()
					b, _ := json.Marshal(st.agent)
					st.mu.Unlock()
					_, _ = c.Write(b)
					_ = c.Close()
				case err == nil && typ == frameFront:
					if f, ok := st.front(); ok {
						b, _ := json.Marshal(f)
						_, _ = c.Write(b)
					}
					_ = c.Close()
				case err == nil && typ == frameKill:
					hangup()
					_ = c.Close()
				default:
					_ = c.Close() // a probe
				}
			}()
		}
	}()

	for {
		select {
		case <-ctx.Done():
			hangup()
			<-exited
			return s.end(st)
		case <-exited:
			<-output
			return s.end(st)
		case a := <-attaches:
			st.attach(a)
			go st.frames(a.conn, hangup)
		}
	}
}

func (s *Server) end(st *serverState) error {
	st.close()
	if s.Ended != nil {
		s.Ended()
	}
	return nil
}

// attachRequest is a client asking for the output, with its size when known.
type attachRequest struct {
	conn       net.Conn
	rows, cols uint16
}

// serverState is what the server's goroutines share.
type serverState struct {
	pty hostPTY

	mu      sync.Mutex
	screen  screen
	clients map[net.Conn]*client
	size    winsize
	closed  bool
	// active is the pane whose size the PTY has: the last to attach with a
	// size, or that the user used. When it goes, the pane used before it
	// takes over. Nil when no pane is left that has a size.
	active *client
	uses   uint64 // how many times a pane became active: the next one's turn

	focus focusFilter // the program's output, as the panes get it

	osc   oscAgentScanner
	agent AgentState // the agent's last OSC 7501 report

	typed, printed time.Time // the last input from someone, and the last output
}

// client is an attached pane. Its output goes through a queue and a goroutine of
// its own, so nothing writes to a pane with mu held. A pane that reads slowly
// slows the program down, as a terminal does. One that stops reading is dropped
// after clientWriteTimeout: it can attach again and get the screen as it is then.
type client struct {
	conn   net.Conn
	out    chan []byte
	finish chan struct{} // the server is ending: send what's queued, then close
	gone   chan struct{} // dropped: stop at once
	size   winsize       // the size it asks for, zero until known
	used   uint64        // when it last became active (st.uses), 0 if never
}

func newClient(conn net.Conn) *client {
	return &client{conn: conn, out: make(chan []byte, clientQueue),
		finish: make(chan struct{}), gone: make(chan struct{})}
}

// writes sends a client its queue until it is dropped or the server ends. The
// first item is the replay, which may be large.
func (st *serverState) writes(cl *client) {
	timeout := replayWriteTimeout
	send := func(b []byte) bool {
		_ = cl.conn.SetWriteDeadline(time.Now().Add(timeout))
		timeout = clientWriteTimeout
		_, err := cl.conn.Write(b)
		return err == nil
	}
	defer func() {
		st.mu.Lock()
		st.drop(cl.conn)
		st.mu.Unlock()
	}()
	for {
		select {
		case <-cl.gone:
			return
		case b := <-cl.out:
			if !send(b) {
				return // too slow or gone
			}
		case <-cl.finish:
			for {
				select {
				case b := <-cl.out:
					if !send(b) {
						return
					}
				default:
					return
				}
			}
		}
	}
}

// drop detaches a client. Call with mu held. It does nothing for one already
// dropped.
func (st *serverState) drop(c net.Conn) {
	cl, ok := st.clients[c]
	if !ok {
		return
	}
	delete(st.clients, c)
	if st.active == cl {
		st.active = nil
		if next := st.lastUsed(); next != nil && !st.closed {
			st.activate(next) // back to the pane used before
		}
	}
	close(cl.gone)
	_ = c.Close()
}

// output writes the program's output to the screen and queues it for each pane.
// It is only called from the PTY's read loop, one chunk at a time, so each pane
// gets the chunks in order. Waiting for a full queue happens with mu released.
func (st *serverState) output(p []byte) {
	st.mu.Lock()
	if st.closed {
		st.mu.Unlock()
		return
	}
	st.printed = time.Now()
	st.screen.Write(p)
	for _, rep := range st.osc.scan(p) {
		rep.Seq, rep.At = st.agent.Seq+1, time.Now()
		st.agent = rep
	}
	if len(st.clients) == 0 {
		st.mu.Unlock()
		return
	}
	b := st.focus.filter(p) // a copy: the read loop reuses p
	if len(b) == 0 {
		st.mu.Unlock()
		return
	}
	var full []*client
	for _, cl := range st.clients {
		select {
		case cl.out <- b:
		default:
			full = append(full, cl)
		}
	}
	st.mu.Unlock()

	for _, cl := range full {
		timer := time.NewTimer(clientWriteTimeout)
		select {
		case cl.out <- b:
		case <-cl.gone:
		case <-timer.C:
			st.mu.Lock()
			st.drop(cl.conn) // stopped reading
			st.mu.Unlock()
		}
		timer.Stop()
	}
}

// attach queues the current state for the client and adds it, under one lock,
// so it neither misses nor repeats output. The replay is sent by the client's
// own writer, not with mu held.
func (st *serverState) attach(a attachRequest) {
	st.mu.Lock()
	defer st.mu.Unlock()
	if st.closed {
		_ = a.conn.Close()
		return
	}
	cl := newClient(a.conn)
	st.clients[a.conn] = cl
	if a.rows > 0 && a.cols > 0 {
		cl.size = winsize{Rows: a.rows, Cols: a.cols}
		st.activate(cl)
	}
	cl.out <- replayWithFocus(st.screen.Replay())
	go st.writes(cl)
}

// A PTY has one size, and the active pane decides it: the last one to attach
// with its size, or that the user switches to, types in, clicks or scrolls in
// (input.go says what counts). Other panes keep their own size, and get output
// laid out for the active pane's. A pane's resize changes the PTY only while
// it is active, or when no pane is. So resizing one machine's window doesn't
// reshape the terminal under another, and a pane that attaches again without
// a size (the Remote proxy, after its connection dropped) doesn't take it.
// When the active pane detaches, the pane used before it takes over, with its
// size: closing a small window gives the terminal back to the big one. What a
// terminal sends by itself (its answers to the program's questions) reaches
// the program only from the active pane, or when no pane is active: the
// program gets one answer, from the terminal whose size it has.

// activate makes cl the active pane and gives the PTY its size. Call with mu
// held.
func (st *serverState) activate(cl *client) {
	st.uses++
	st.active, cl.used = cl, st.uses
	st.resize(cl.size)
}

// lastUsed is the pane with a size that was active last, or nil. Call with
// mu held.
func (st *serverState) lastUsed() *client {
	var last *client
	for _, cl := range st.clients {
		if cl.size.Rows == 0 || cl.size.Cols == 0 {
			continue
		}
		if last == nil || cl.used > last.used {
			last = cl
		}
	}
	return last
}

// resized records the size a pane asks for, and applies it if the pane is
// active or no pane is. Call with mu held.
func (st *serverState) resized(c net.Conn, ws winsize) {
	cl, ok := st.clients[c]
	if !ok {
		return
	}
	cl.size = ws
	if st.active == cl || st.active == nil {
		st.activate(cl)
	}
}

// input takes what pane c sent: if the user did something there, the pane
// becomes active, with the size it last asked for. It returns what to write to
// the PTY: all of it from the active pane, or when none is; from another, only
// the user's doing. Focus reports go only to a program that asked for them.
// Call with mu held.
func (st *serverState) input(c net.Conn, p []byte) []byte {
	cl, ok := st.clients[c]
	if !ok {
		return p
	}
	control, all, acts := sortInput(p, st.focus.program)
	if control {
		st.typed = time.Now()
	}
	if control && st.active != cl && cl.size.Rows != 0 && cl.size.Cols != 0 {
		st.activate(cl)
	}
	if st.active == nil || st.active == cl {
		return all
	}
	return acts
}

// resize gives the PTY a size. Call with mu held.
func (st *serverState) resize(ws winsize) {
	if ws == st.size {
		if st.screen.Exact() || ws.Rows <= 1 {
			return
		}
		// Same size (another session's pane): nudge so full-screen programs
		// redraw for a client that can't get the exact state.
		nudge := ws
		nudge.Rows--
		_ = st.pty.Resize(nudge)
	}
	st.screen.Resize(int(ws.Rows), int(ws.Cols))
	_ = st.pty.Resize(ws)
	st.size = ws
}

// front names the program in front of the PTY, and says when the terminal was
// last used. It reads the PTY's descriptor,
// so like resize it runs with mu held and not once the server is closed: Serve
// closes the PTY after that.
func (st *serverState) front() (Front, bool) {
	st.mu.Lock()
	defer st.mu.Unlock()
	if st.closed {
		return Front{}, false
	}
	f, ok := st.pty.Front()
	f.Active = st.typed
	if !f.Shell && st.printed.After(f.Active) {
		f.Active = st.printed
	}
	return f, ok
}

func (st *serverState) text() string {
	st.mu.Lock()
	defer st.mu.Unlock()
	if st.closed {
		return ""
	}
	return st.screen.Text()
}

// close ends the server's state. Each pane is sent what is already queued for
// it, the program's last output, and is then closed by its writer.
func (st *serverState) close() {
	st.mu.Lock()
	defer st.mu.Unlock()
	if st.closed {
		return
	}
	st.closed = true
	for _, cl := range st.clients {
		close(cl.finish)
	}
	st.screen.Close()
}

// frames handles one client's input, resizes and kill.
func (st *serverState) frames(c net.Conn, hangup func()) {
	defer func() {
		st.mu.Lock()
		st.drop(c)
		st.mu.Unlock()
		_ = c.Close()
	}()
	for {
		typ, p, err := readFrame(c)
		if err != nil {
			return
		}
		switch typ {
		case frameInput:
			st.mu.Lock()
			if !st.closed {
				p = st.input(c, p)
			}
			st.mu.Unlock()
			if len(p) > 0 {
				_, _ = st.pty.Write(p)
			}
		case frameResize:
			if len(p) != 4 {
				continue
			}
			ws := winsize{Rows: binary.BigEndian.Uint16(p), Cols: binary.BigEndian.Uint16(p[2:])}
			if ws.Rows == 0 || ws.Cols == 0 {
				continue
			}
			st.mu.Lock()
			if !st.closed {
				st.resized(c, ws)
			}
			st.mu.Unlock()
		case frameKill:
			hangup()
			return
		}
	}
}

// Running reports whether a server answers on socket.
func Running(socket string) bool {
	c, err := net.DialTimeout("unix", socket, time.Second)
	if err != nil {
		return false
	}
	_ = c.Close()
	return true
}

// Kill ends the terminal on socket (its shell is hung up).
func Kill(socket string) error {
	c, err := net.DialTimeout("unix", socket, time.Second)
	if err != nil {
		return err
	}
	defer c.Close()
	return writeFrame(c, frameKill, nil)
}

// Send types data into the shell on socket without attaching, so nobody
// watching sees a client come or go. The reply popup uses it to answer a
// session.
func Send(socket string, data []byte) error {
	c, err := net.DialTimeout("unix", socket, time.Second)
	if err != nil {
		return ErrEnded
	}
	defer c.Close()
	return writeFrame(c, frameWrite, data)
}

// ScreenText returns the terminal's current screen and history as plain text.
func ScreenText(socket string) (string, error) {
	c, err := net.DialTimeout("unix", socket, time.Second)
	if err != nil {
		return "", ErrEnded
	}
	defer c.Close()
	if err := writeFrame(c, frameText, nil); err != nil {
		return "", err
	}
	_ = c.SetReadDeadline(time.Now().Add(5 * time.Second))
	b, err := io.ReadAll(c)
	return string(b), err
}

// modeReply answers a mode frame.
type modeReply struct {
	OK bool `json:"ok"`
}

// CheckMode asks the terminal on socket whether it attaches in mode: a
// *ModeError when it doesn't, or when it's older than the question (it
// closes without an answer). ErrEnded when there's no terminal.
func CheckMode(socket, mode string) error {
	if mode == "" || mode == ModeStream {
		return nil // every server has it
	}
	c, err := net.DialTimeout("unix", socket, time.Second)
	if err != nil {
		return ErrEnded
	}
	defer c.Close()
	if err := writeFrame(c, frameMode, []byte(mode)); err != nil {
		return ErrEnded
	}
	_ = c.SetReadDeadline(time.Now().Add(2 * time.Second))
	b, _ := io.ReadAll(c)
	var r modeReply
	if json.Unmarshal(b, &r) != nil || !r.OK {
		return &ModeError{Mode: mode}
	}
	return nil
}

// Foreground returns the program in front of the terminal on socket. ok is
// false when the server can't tell, or is older than this question.
func Foreground(socket string) (f Front, ok bool) {
	c, err := net.DialTimeout("unix", socket, time.Second)
	if err != nil {
		return Front{}, false
	}
	defer c.Close()
	if err := writeFrame(c, frameFront, nil); err != nil {
		return Front{}, false
	}
	_ = c.SetReadDeadline(time.Now().Add(2 * time.Second))
	b, err := io.ReadAll(c)
	if err != nil || len(b) == 0 || json.Unmarshal(b, &f) != nil {
		return Front{}, false
	}
	return f, f.Shell || f.Name != ""
}
