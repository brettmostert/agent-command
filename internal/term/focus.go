package term

import (
	"bytes"
	"strings"
)

// Focus reporting (mode 1004) is how a pane says the user switched to it:
// its terminal sends ESC[I when its window or pane gains focus. The server
// turns it on in every pane, after the replay, and keeps it on: it takes 1004
// out of the program's ESC[?…l, and turns it on again after a full reset
// (ESC c). It notes whether the program itself asked for focus reports, and
// passes them to the program only if it did (input.go). A client turns focus
// reporting off when it detaches, as it does the program's other modes.

const (
	focusOn   = "\x1b[?1004h"
	fullReset = "\x1bc"
	// maxModeSeq is the longest ESC[?…h or ESC[?…l kept to finish in the
	// next read: longer, it passes as it is.
	maxModeSeq = 64
)

// focusFilter is what the panes get of the program's output.
type focusFilter struct {
	program bool   // the program asked for focus reports
	carry   []byte // a mode sequence the last read cut off
}

// filter returns p as the panes get it. A mode sequence p cuts off is kept,
// and sent with the next read.
func (f *focusFilter) filter(p []byte) []byte {
	buf := p
	if len(f.carry) > 0 {
		buf = append(append([]byte(nil), f.carry...), p...)
		f.carry = nil
	}
	out := make([]byte, 0, len(buf)+len(focusOn))
	for len(buf) > 0 {
		i := bytes.IndexByte(buf, 0x1b)
		if i < 0 {
			return append(out, buf...)
		}
		out = append(out, buf[:i]...)
		buf = buf[i:]
		switch {
		case bytes.HasPrefix(buf, []byte(fullReset)):
			f.program = false
			out = append(out, fullReset+focusOn...)
			buf = buf[len(fullReset):]
		case bytes.HasPrefix(buf, []byte("\x1b[?")):
			n, ok := modeEnd(buf)
			if !ok {
				if len(buf) <= maxModeSeq {
					f.carry = append([]byte(nil), buf...)
					return out
				}
				return append(out, buf...)
			}
			out = append(out, f.mode(buf[:n])...)
			buf = buf[n:]
		default:
			out = append(out, buf[0])
			buf = buf[1:]
		}
	}
	return out
}

// modeEnd measures an ESC[? sequence: its parameters, then its final byte.
// It reports false if buf ends first.
func modeEnd(buf []byte) (int, bool) {
	for i := 3; i < len(buf); i++ {
		if c := buf[i]; (c < '0' || c > '9') && c != ';' {
			return i + 1, true
		}
	}
	return 0, false
}

// mode returns an ESC[?… sequence as the panes get it, noting what it does
// to focus reporting.
func (f *focusFilter) mode(seq []byte) []byte {
	final := seq[len(seq)-1]
	if final != 'h' && final != 'l' {
		return seq
	}
	params := strings.Split(string(seq[3:len(seq)-1]), ";")
	kept := params[:0:0]
	for _, p := range params {
		if p == "1004" {
			f.program = final == 'h'
			if final == 'l' {
				continue // the panes keep reporting focus
			}
		}
		kept = append(kept, p)
	}
	if len(kept) == len(params) {
		return seq
	}
	if len(kept) == 0 {
		return nil
	}
	return []byte("\x1b[?" + strings.Join(kept, ";") + string(final))
}

// replay returns a pane's replay as it gets it: without the program's
// ESC[?1004l, and with focus reporting on at the end.
func replayWithFocus(replay []byte) []byte {
	var f focusFilter
	out := f.filter(replay)
	out = append(out, f.carry...)
	return append(out, focusOn...)
}
