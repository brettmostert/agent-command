package transcript

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"
)

// brief is an entry as the tests compare it: what a client shows.
func brief(e Entry) string {
	s := e.Kind
	for _, f := range []string{e.Tool, e.ToolID, e.Summary, e.Text} {
		if f != "" {
			s += " | " + f
		}
	}
	if e.Error {
		s += " | error"
	}
	return s
}

func briefs(es []Entry) []string {
	out := make([]string, len(es))
	for i, e := range es {
		out[i] = brief(e)
	}
	return out
}

func TestClaudeReadsWhatYouAndTheAgentDid(t *testing.T) {
	var r Reader
	got, err := r.Claude("testdata/claude.jsonl")
	if err != nil {
		t.Fatal(err)
	}
	want := []string{
		"prompt | /model opus",
		"prompt | fix the auth bug",
		"reply | I'll look at the **token** check first.",
		"tool | Bash | toolu_1 | go test ./internal/remote …",
		"result | toolu_1 | ok  internal/remote  1.2s",
		"tool | Read | toolu_2 | /work/internal/remote/auth.go",
		"tool | mcp__linear__get_issue | toolu_3 | PAN-1",
		"result | toolu_2 | package remote\n[image]",
		"result | toolu_3 | not found | error",
		"tool | ToolSearch | toolu_4 | select:Monitor",
		"result | toolu_4 | Loaded Monitor",
		"note | Interrupted",
		"prompt | ! ls",
		"note | go.mod\nmain.go",
		"note | The conversation was compacted",
		"prompt | what about this?\n\n[image]",
		"reply | Fixed.",
		"note | Interrupted",
	}
	if g := briefs(got); strings.Join(g, "\n") != strings.Join(want, "\n") {
		t.Fatalf("entries:\n%s\nwant:\n%s", strings.Join(g, "\n"), strings.Join(want, "\n"))
	}
	for i, e := range got {
		if e.Seq != i {
			t.Errorf("entry %d has seq %d", i, e.Seq)
		}
	}
	if want := time.Date(2026, 12, 1, 10, 0, 3, 0, time.UTC); !got[1].Time.Equal(want) {
		t.Errorf("the prompt's time is %v, want %v", got[1].Time, want)
	}
	if got[3].Input != "{\n  \"command\": \"go test ./internal/remote\\ngo vet ./...\",\n  \"description\": \"Run the tests\"\n}" {
		t.Errorf("Bash's input is %q", got[3].Input)
	}
}

func TestClaudeFollowsAGrowingTranscript(t *testing.T) {
	path := filepath.Join(t.TempDir(), "c.jsonl")
	write(t, path, prompt("one")+"\n")
	var r Reader
	first, err := r.Claude(path)
	if err != nil || len(first) != 1 {
		t.Fatalf("first read: %v, %v", briefs(first), err)
	}
	// A line still being written isn't read until it ends.
	appendTo(t, path, prompt("two")+"\n"+prompt("three")[:20])
	got, _ := r.Claude(path)
	if g := briefs(got); len(g) != 2 || g[1] != "prompt | two" {
		t.Fatalf("after a line and a half: %v", g)
	}
	appendTo(t, path, prompt("three")[20:]+"\n")
	got, _ = r.Claude(path)
	if g := briefs(got); len(g) != 3 || g[2] != "prompt | three" || got[2].Seq != 2 {
		t.Fatalf("after the line ended: %v", g)
	}
	if briefs(first)[0] != "prompt | one" || len(first) != 1 {
		t.Errorf("an earlier read changed: %v", briefs(first))
	}
}

func TestClaudeReadsAReplacedTranscriptAgain(t *testing.T) {
	path := filepath.Join(t.TempDir(), "c.jsonl")
	write(t, path, prompt("one")+"\n"+prompt("two")+"\n")
	var r Reader
	if got, _ := r.Claude(path); len(got) != 2 {
		t.Fatalf("got %v", briefs(got))
	}
	write(t, path, prompt("new")+"\n") // shorter: rewritten
	got, err := r.Claude(path)
	if g := briefs(got); err != nil || len(g) != 1 || g[0] != "prompt | new" {
		t.Fatalf("after a rewrite: %v, %v", g, err)
	}
	if err := os.Remove(path); err != nil {
		t.Fatal(err)
	}
	if got, err := r.Claude(path); err != nil || len(got) != 0 {
		t.Fatalf("a missing transcript: %v, %v", briefs(got), err)
	}
}

func TestClaudeCutsLongTexts(t *testing.T) {
	path := filepath.Join(t.TempDir(), "c.jsonl")
	long := strings.Repeat("é", MaxText) // two bytes each
	write(t, path, prompt(long)+"\n")
	var r Reader
	got, err := r.Claude(path)
	if err != nil || len(got) != 1 {
		t.Fatalf("%v, %v", len(got), err)
	}
	if e := got[0]; !e.Cut || len(e.Text) > MaxText || !strings.HasPrefix(long, e.Text) {
		t.Errorf("cut: %v, %d bytes", e.Cut, len(e.Text))
	}
}

func TestReaderKeepsTheLastFewTranscripts(t *testing.T) {
	dir := t.TempDir()
	var r Reader
	for i := range keep + 2 {
		path := filepath.Join(dir, fmt.Sprintf("%d.jsonl", i))
		write(t, path, prompt("p")+"\n")
		if _, err := r.Claude(path); err != nil {
			t.Fatal(err)
		}
	}
	if len(r.files) != keep || len(r.order) != keep {
		t.Fatalf("kept %d files, %d in order", len(r.files), len(r.order))
	}
	if _, ok := r.files[filepath.Join(dir, "0.jsonl")]; ok {
		t.Error("the least recently read is still kept")
	}
}

func TestSummary(t *testing.T) {
	for _, c := range []struct{ tool, input, want string }{
		{"Grep", `{"pattern":"verifyToken","path":"internal"}`, "verifyToken"},
		{"Agent", `{"description":"Explore auth code","prompt":"Look at …"}`, "Explore auth code"},
		{"WebFetch", `{"url":"https://example.com","prompt":"read it"}`, "https://example.com"},
		{"Edit", `{"old_string":"a"}`, ""},
		{"mcp__x__y", `{"b":"second","a":"  first  line  "}`, "first line"},
		{"mcp__x__y", `{"n":3}`, ""},
		{"Bash", `not json`, ""},
		{"Bash", fmt.Sprintf(`{"command":%q}`, strings.Repeat("x", maxSummary+5)), strings.Repeat("x", maxSummary) + " …"},
	} {
		if got := summary(c.tool, []byte(c.input)); got != c.want {
			t.Errorf("summary(%s, %s) = %q, want %q", c.tool, c.input, got, c.want)
		}
	}
}

func prompt(text string) string {
	return fmt.Sprintf(`{"type":"user","message":{"role":"user","content":%q}}`, text)
}

func write(t *testing.T, path, s string) {
	t.Helper()
	if err := os.WriteFile(path, []byte(s), 0o600); err != nil {
		t.Fatal(err)
	}
}

func appendTo(t *testing.T, path, s string) {
	t.Helper()
	f, err := os.OpenFile(path, os.O_APPEND|os.O_WRONLY, 0)
	if err != nil {
		t.Fatal(err)
	}
	defer f.Close()
	if _, err := f.WriteString(s); err != nil {
		t.Fatal(err)
	}
}
