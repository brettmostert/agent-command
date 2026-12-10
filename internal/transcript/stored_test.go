package transcript

import (
	"os"
	"path/filepath"
	"reflect"
	"testing"
)

func touch(t *testing.T, path string) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o700); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte("x"), 0o600); err != nil {
		t.Fatal(err)
	}
}

func TestStoredBesideAClaudeTranscriptIsItsMemoryAndLargeToolOutput(t *testing.T) {
	project := t.TempDir()
	path := filepath.Join(project, "c0ffee.jsonl")
	touch(t, path)
	touch(t, filepath.Join(project, "memory", "MEMORY.md"))
	touch(t, filepath.Join(project, "c0ffee", "tool-results", "big.txt"))
	touch(t, filepath.Join(project, "other", "tool-results", "big.txt")) // another session's

	want := []Stored{
		{What: "Claude's notes on this project (its memory)", Path: filepath.Join(project, "memory")},
		{What: "Tool output too big for its transcript", Path: filepath.Join(project, "c0ffee", "tool-results")},
	}
	if got := StoredBeside(path); !reflect.DeepEqual(got, want) {
		t.Fatalf("got %+v\nwant %+v", got, want)
	}
}

func TestStoredBesideAnAntigravityTranscriptIsItsPlanFiles(t *testing.T) {
	brain := filepath.Join(t.TempDir(), "brain", "conv-1")
	path := filepath.Join(brain, ".system_generated", "logs", "transcript.jsonl")
	touch(t, path)
	touch(t, filepath.Join(brain, ".system_generated", "logs", "transcript_full.jsonl"))
	touch(t, filepath.Join(brain, "task.md"))
	touch(t, filepath.Join(brain, "walkthrough.md"))

	want := []Stored{
		{What: "Antigravity's task list", Path: filepath.Join(brain, "task.md")},
		{What: "Antigravity's walkthrough", Path: filepath.Join(brain, "walkthrough.md")},
		{What: "Its transcript with each tool's arguments in full", Path: filepath.Join(brain, ".system_generated", "logs", "transcript_full.jsonl")},
	}
	if got := StoredBeside(path); !reflect.DeepEqual(got, want) {
		t.Fatalf("got %+v\nwant %+v", got, want)
	}
}

func TestStoredBesideNothingIsNothing(t *testing.T) {
	if got := StoredBeside(""); got != nil {
		t.Errorf("no transcript: %+v", got)
	}
	path := filepath.Join(t.TempDir(), "c0ffee.jsonl")
	touch(t, path)
	if got := StoredBeside(path); got != nil {
		t.Errorf("a transcript alone: %+v", got)
	}
}
