//go:build !windows

package term

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestSortInput(t *testing.T) {
	// all is what the active pane writes, acts what another does: here, for a
	// program that didn't ask for focus reports.
	for _, c := range []struct {
		name      string
		in        string
		control   bool
		all, acts string
	}{
		{"a key", "a", true, "a", "a"},
		{"Enter", "\r", true, "\r", "\r"},
		{"a lone Escape", "\x1b", true, "\x1b", "\x1b"},
		{"Alt+b", "\x1bb", true, "\x1bb", "\x1bb"},
		{"an arrow", "\x1b[A", true, "\x1b[A", "\x1b[A"},
		{"an arrow in application mode", "\x1bOA", true, "\x1bOA", "\x1bOA"},
		{"F5", "\x1b[15~", true, "\x1b[15~", "\x1b[15~"},
		{"a key in the kitty protocol", "\x1b[97;5u", true, "\x1b[97;5u", "\x1b[97;5u"},
		{"Shift+F3, the same as a cursor report", "\x1b[1;2R", true, "\x1b[1;2R", "\x1b[1;2R"},
		{"a paste", "\x1b[200~hi\x1b[201~", true, "\x1b[200~hi\x1b[201~", "\x1b[200~hi\x1b[201~"},
		{"a click", "\x1b[<0;10;5M", true, "\x1b[<0;10;5M", "\x1b[<0;10;5M"},
		{"a release", "\x1b[<0;10;5m", true, "\x1b[<0;10;5m", "\x1b[<0;10;5m"},
		{"a scroll", "\x1b[<64;10;5M", true, "\x1b[<64;10;5M", "\x1b[<64;10;5M"},
		{"a drag", "\x1b[<32;10;5M", true, "\x1b[<32;10;5M", "\x1b[<32;10;5M"},
		{"an X10 click", "\x1b[M #!", true, "\x1b[M #!", "\x1b[M #!"},
		{"a cut-off sequence", "\x1b[?62", true, "\x1b[?62", "\x1b[?62"},
		{"a cut-off OSC", "\x1b]11;rgb:0", true, "\x1b]11;rgb:0", "\x1b]11;rgb:0"},

		{"switching to the pane", "\x1b[I", true, "", ""},
		{"focus lost", "\x1b[O", false, "", ""},

		{"device attributes", "\x1b[?62;22c", false, "\x1b[?62;22c", ""},
		{"secondary device attributes", "\x1b[>1;10;0c", false, "\x1b[>1;10;0c", ""},
		{"the cell size", "\x1b[6;16;8t", false, "\x1b[6;16;8t", ""},
		{"the color scheme", "\x1b[?997;2n", false, "\x1b[?997;2n", ""},
		{"a status report", "\x1b[0n", false, "\x1b[0n", ""},
		{"a mode's state", "\x1b[?2026;2$y", false, "\x1b[?2026;2$y", ""},
		{"the keyboard flags", "\x1b[?0u", false, "\x1b[?0u", ""},
		{"the cursor, asked with ?", "\x1b[?5;1R", false, "\x1b[?5;1R", ""},
		{"a color, ended by ST", "\x1b]11;rgb:0000/0000/0000\x1b\\", false, "\x1b]11;rgb:0000/0000/0000\x1b\\", ""},
		{"a color, ended by BEL", "\x1b]10;rgb:ffff/ffff/ffff\x07", false, "\x1b]10;rgb:ffff/ffff/ffff\x07", ""},
		{"the terminal's name", "\x1bP>|ghostty 1.2\x1b\\", false, "\x1bP>|ghostty 1.2\x1b\\", ""},
		{"a graphics answer", "\x1b_Gi=1;OK\x1b\\", false, "\x1b_Gi=1;OK\x1b\\", ""},
		{"hovering", "\x1b[<35;10;5M", false, "\x1b[<35;10;5M", ""},
		{"hovering, X10", "\x1b[MC#!", false, "\x1b[MC#!", ""},
		{"hovering, urxvt", "\x1b[67;10;5M", false, "\x1b[67;10;5M", ""},
		{"Claude Code's two answers", "\x1b[6;18;9t\x1b[?62;22c", false, "\x1b[6;18;9t\x1b[?62;22c", ""},

		{"answers then a key", "\x1b[?62;22cx", true, "\x1b[?62;22cx", "x"},
		{"a key between answers", "\x1b[6;18;9ty\x1b[?997;1n", true, "\x1b[6;18;9ty\x1b[?997;1n", "y"},
		{"focus between keys", "a\x1b[Ib\x1b[Oc", true, "abc", "abc"},
	} {
		t.Run(c.name, func(t *testing.T) {
			control, all, acts := sortInput([]byte(c.in), false)
			if control != c.control || string(all) != c.all || string(acts) != c.acts {
				t.Errorf("sortInput(%q) = %v, %q, %q; want %v, %q, %q", c.in, control, all, acts, c.control, c.all, c.acts)
			}
		})
	}
}

// A program that asked for focus reports gets them: switching to a pane
// from any pane, losing focus only from the active one.
func TestSortInputWithFocusReports(t *testing.T) {
	control, all, acts := sortInput([]byte("\x1b[I"), true)
	if !control || string(all) != "\x1b[I" || string(acts) != "\x1b[I" {
		t.Errorf("focus in = %v, %q, %q", control, all, acts)
	}
	control, all, acts = sortInput([]byte("\x1b[O"), true)
	if control || string(all) != "\x1b[O" || string(acts) != "" {
		t.Errorf("focus out = %v, %q, %q", control, all, acts)
	}
}

// Every attached terminal answers a full-screen program's questions on each
// frame. Those answers must not take the size, or two panes take it from each
// other, many times a second.
func TestATerminalsAnswersDoNotTakeTheSize(t *testing.T) {
	sock, _ := startServer(t)
	a := attachSized(t, sock, 24, 80)
	attachSized(t, sock, 30, 100)
	a.in <- []byte("\x1b[6;16;8t\x1b[?62;22c\x1b[?997;1n\x1b[<35;3;4M")
	clearLine(t, sock)
	wantSize(t, sock, a.out, "30x100")
}

func TestSwitchingToAPaneTakesTheSize(t *testing.T) {
	sock, _ := startServer(t)
	a := attachSized(t, sock, 24, 80)
	b := attachSized(t, sock, 30, 100)
	a.in <- []byte("\x1b[I")
	clearLine(t, sock)
	wantSize(t, sock, a.out, "24x80")

	b.in <- []byte("\x1b[<0;3;4M") // a click
	clearLine(t, sock)
	wantSize(t, sock, a.out, "30x100")
}

// clearLine clears the shell's line (Ctrl+U), where a report sent to it stays
// in a shell without line editing (dash).
func clearLine(t *testing.T, sock string) {
	t.Helper()
	settle()
	if err := Send(sock, []byte{0x15}); err != nil {
		t.Fatal(err)
	}
	settle() // each Send is its own connection: let this one land first
}

// The program gets one answer to each question: the active pane's.
func TestOnlyTheActivePanesAnswersReachTheProgram(t *testing.T) {
	sock, dir := startServer(t)
	a := attachSized(t, sock, 24, 80)
	b := attachSized(t, sock, 30, 100)
	got := filepath.Join(dir, "in.txt")
	b.in <- []byte("stty -echo; cat -v > " + got + "\n")
	settle()
	a.in <- []byte("\x1b[?61c") // not active: dropped
	b.in <- []byte("\x1b[?62c")
	a.in <- []byte("\x1b[<35;3;4M") // hovering, not active: dropped
	settle()
	b.in <- []byte("\n\x04")
	var s string
	waitFor(t, "cat to finish", func() bool {
		data, _ := os.ReadFile(got)
		s = string(data)
		return strings.Contains(s, "\n")
	})
	if !strings.Contains(s, "^[[?62c") || strings.Contains(s, "?61c") || strings.Contains(s, "35;3;4") {
		t.Errorf("the program got %q, want only the active pane's answer", s)
	}
}

// A pane that isn't active still types: its keys reach the program, and make
// it active.
func TestAKeyFromAnotherPaneStillReachesTheProgram(t *testing.T) {
	sock, dir := startServer(t)
	a := attachSized(t, sock, 24, 80)
	attachSized(t, sock, 30, 100)
	got := filepath.Join(dir, "keys.txt")
	a.in <- []byte("echo typed-$((40+2)) > " + got + "\n")
	waitFor(t, "the command to run", func() bool {
		data, _ := os.ReadFile(got)
		return strings.Contains(string(data), "typed-42")
	})
	wantSize(t, sock, a.out, "24x80")
}
