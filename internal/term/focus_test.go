//go:build !windows

package term

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestFocusFilter(t *testing.T) {
	for _, c := range []struct {
		name, in, want string
		program        bool // whether the program asked for focus reports, after
	}{
		{"text", "hello", "hello", false},
		{"other modes", "\x1b[?25l\x1b[?2004h", "\x1b[?25l\x1b[?2004h", false},
		{"the program asks for focus reports", "\x1b[?1004h", "\x1b[?1004h", true},
		{"the program turns them off: the panes keep them", "a\x1b[?1004lb", "ab", false},
		{"off, with other modes", "\x1b[?1004;2004l", "\x1b[?2004l", false},
		{"off, in the middle", "\x1b[?2004;1004;25l", "\x1b[?2004;25l", false},
		{"on, with other modes", "\x1b[?1004;2004h", "\x1b[?1004;2004h", true},
		{"a full reset turns them on again", "\x1b[?1004h\x1bc", "\x1b[?1004h\x1bc\x1b[?1004h", false},
		{"another ESC[? sequence", "\x1b[?2026$p", "\x1b[?2026$p", false},
		{"a lone ESC", "a\x1b", "a\x1b", false},
	} {
		t.Run(c.name, func(t *testing.T) {
			var f focusFilter
			if got := string(f.filter([]byte(c.in))); got != c.want {
				t.Errorf("filter(%q) = %q, want %q", c.in, got, c.want)
			}
			if f.program != c.program {
				t.Errorf("program = %v, want %v", f.program, c.program)
			}
		})
	}
}

func TestFocusFilterFinishesASequenceInTheNextRead(t *testing.T) {
	var f focusFilter
	got := string(f.filter([]byte("ab\x1b[?10")))
	got += string(f.filter([]byte("04;25lcd")))
	if got != "ab\x1b[?25lcd" {
		t.Errorf("filtered = %q", got)
	}
}

func TestAReplayEndsWithFocusReportingOn(t *testing.T) {
	if got := string(replayWithFocus([]byte("x\x1b[?1004l\x1b[?25"))); got != "x\x1b[?25\x1b[?1004h" {
		t.Errorf("replay = %q", got)
	}
}

func TestAPaneGetsFocusReportingOn(t *testing.T) {
	sock, _ := startServer(t)
	a := attachSized(t, sock, 24, 80)
	waitFor(t, "focus reporting on", func() bool { return strings.Contains(a.out.String(), focusOn) })
}

// A shell didn't ask for focus reports, so switching panes types nothing into
// it. A program that asked gets them.
func TestFocusReportsReachOnlyAProgramThatAskedForThem(t *testing.T) {
	sock, dir := startServer(t)
	a := attachSized(t, sock, 24, 80)
	run := func(name, before string) string {
		got := filepath.Join(dir, name)
		a.in <- []byte("stty -echo; " + before + "cat -v > " + got + "\n")
		settle()
		a.in <- []byte("\x1b[O\x1b[Ix\n\x04")
		var s string
		waitFor(t, "cat to finish", func() bool {
			data, _ := os.ReadFile(got)
			s = string(data)
			return strings.Contains(s, "x")
		})
		return s
	}
	if got := run("shell.txt", ""); got != "x\n" {
		t.Errorf("a program that didn't ask got %q, want %q", got, "x\n")
	}
	if got := run("asked.txt", `printf '\033[?1004h'; `); got != "^[[O^[[Ix\n" {
		t.Errorf("a program that asked got %q, want %q", got, "^[[O^[[Ix\n")
	}
}
