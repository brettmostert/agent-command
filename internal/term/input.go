package term

// A pane's input is partly what the user does there (keys, a paste, a click,
// a scroll, switching to the pane) and partly what its terminal sends by
// itself: answers to the program's questions (ESC[c, ESC[16t and the like),
// and the mouse moving with no button held. Only the user's doing makes a
// pane the active one. A full-screen program such as Claude Code asks its
// questions on every frame it draws: if each pane's answers counted, two
// panes would take the size from each other, and the program would redraw
// for each.
//
// Switching to a pane is its terminal's focus report, ESC[I. The server turns
// focus reports on in every pane (focus.go), so they come whether or not the
// program asked for them, and reach the program only if it did.

// inputKind is what a key or sequence from a pane is.
type inputKind int

const (
	userInput     inputKind = iota // the user's doing
	terminalInput                  // what the terminal sent by itself
	focusIn                        // the user switched to the pane: ESC[I
	focusOut                       // the pane lost focus: ESC[O
)

// sortInput reads what a pane sent. control reports whether any of it is the
// user's doing, switching to the pane included. all is what to write to the
// program from the active pane; acts, from another (the user's doing only).
// Focus reports are in them only if the program asked for them (focus).
func sortInput(p []byte, focus bool) (control bool, all, acts []byte) {
	all, acts = p[:0:0], p[:0:0]
	for i := 0; i < len(p); {
		n, kind := nextInput(p[i:])
		seq := p[i : i+n]
		i += n
		switch kind {
		case userInput:
			control = true
			all, acts = append(all, seq...), append(acts, seq...)
		case terminalInput:
			all = append(all, seq...)
		case focusIn:
			control = true
			if focus {
				all, acts = append(all, seq...), append(acts, seq...)
			}
		case focusOut:
			if focus {
				all = append(all, seq...)
			}
		}
	}
	return control, all, acts
}

// nextInput measures the first key or sequence in p, at least one byte, and
// says what it is. A sequence p cuts off is the rest of p, and counts as the
// user's: so does a lone ESC.
func nextInput(p []byte) (int, inputKind) {
	if p[0] != 0x1b || len(p) == 1 {
		return 1, userInput
	}
	switch p[1] {
	case '[':
		return nextCSI(p)
	case ']', 'P', '_', '^', 'X': // OSC, DCS, APC, PM, SOS: only answers come in these
		if n, ok := stringEnd(p); ok {
			return n, terminalInput
		}
		return len(p), userInput
	case 'O': // SS3: F1 to F4, and the arrows in application mode
		return min(3, len(p)), userInput
	}
	return 2, userInput // Alt with a key
}

// own is terminalInput if the terminal sent a sequence by itself, else
// userInput.
func own(yes bool) inputKind {
	if yes {
		return terminalInput
	}
	return userInput
}

// stringEnd finds the end of an OSC, DCS, APC, PM or SOS string: BEL or ST.
func stringEnd(p []byte) (int, bool) {
	for i := 2; i < len(p); i++ {
		switch {
		case p[i] == 0x07:
			return i + 1, true
		case p[i] == 0x1b && i+1 < len(p) && p[i+1] == '\\':
			return i + 2, true
		}
	}
	return 0, false
}

// nextCSI measures a CSI sequence (p starts with ESC [) and says what it is.
func nextCSI(p []byte) (int, inputKind) {
	i := 2
	var prefix byte
	if i < len(p) && p[i] >= '<' && p[i] <= '?' {
		prefix = p[i]
		i++
	}
	start := i
	for i < len(p) && p[i] >= 0x30 && p[i] <= 0x3f {
		i++
	}
	params := p[start:i]
	interStart := i
	for i < len(p) && p[i] >= 0x20 && p[i] <= 0x2f {
		i++
	}
	inter := p[interStart:i]
	if i >= len(p) {
		return len(p), userInput
	}
	final := p[i]
	n := i + 1
	if final < 0x40 || final > 0x7e {
		return n, userInput // not a CSI sequence after all
	}
	switch final {
	case 'c': // device attributes: ESC[?…c, ESC[>…c, ESC[=…c
		return n, own(prefix != 0)
	case 't', 'n': // window reports, such as the cell size (ESC[6;h;wt), and
		// status reports, such as the color scheme (ESC[?997;1n)
		return n, terminalInput
	case 'y': // a mode's state: ESC[?…$y
		return n, own(len(inter) > 0 && inter[0] == '$')
	case 'u': // the keyboard flags: ESC[?…u (a key is ESC[…u, with no ?)
		return n, own(prefix == '?')
	case 'R': // the cursor's position, ESC[?…R (ESC[1;2R is also Shift+F3)
		return n, own(prefix == '?')
	case 'I', 'O': // focus reports: ESC[I, ESC[O
		if prefix != 0 || len(params) > 0 || len(inter) > 0 {
			return n, userInput
		}
		if final == 'I' {
			return n, focusIn
		}
		return n, focusOut
	case 'M', 'm':
		if prefix == '<' { // SGR mouse: ESC[<b;x;yM
			return n, own(hover(firstParam(params)))
		}
		if prefix == 0 && len(params) == 0 && final == 'M' { // X10 mouse: ESC[M and 3 bytes
			if n+3 > len(p) {
				return len(p), userInput
			}
			return n + 3, own(hover(int(p[n]) - 32))
		}
		if prefix == 0 && final == 'M' && len(params) > 0 { // urxvt mouse: ESC[b;x;yM
			return n, own(hover(firstParam(params) - 32))
		}
	}
	return n, userInput
}

// hover reports whether a mouse report's button code is the mouse moving with
// no button held: the motion bit, and "no button".
func hover(b int) bool {
	return b >= 0 && b&32 != 0 && b&64 == 0 && b&3 == 3
}

// firstParam is the first number in a CSI sequence's parameters, or -1.
func firstParam(params []byte) int {
	v, seen := 0, false
	for _, c := range params {
		if c < '0' || c > '9' {
			break
		}
		v, seen = v*10+int(c-'0'), true
	}
	if !seen {
		return -1
	}
	return v
}
