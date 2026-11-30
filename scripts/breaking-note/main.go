// Command breaking-note checks that a breaking PR says what users should expect.
//
//	PR_TITLE=… PR_BODY=… go run ./scripts/breaking-note
//
// The squash commit takes the PR's title and body, and release-please puts a
// BREAKING CHANGE footer in the changelog's breaking section, which is the
// release notes' "what to expect". So a breaking PR (a "!" in its title, or a
// footer) must end its body with that footer: anything after it, such as a
// "Generated with" line, would become part of the note.
package main

import (
	"fmt"
	"os"
	"regexp"
	"strings"
)

var (
	bang    = regexp.MustCompile(`^[a-z]+(\([^)]*\))?!: `)
	footer  = regexp.MustCompile(`(?m)^BREAKING[ -]CHANGE: `)
	comment = regexp.MustCompile(`(?s)<!--.*?-->`)
	// A git trailer GitHub or an author adds after the footer, such as Co-authored-by.
	trailer = regexp.MustCompile(`^[A-Za-z][A-Za-z-]*: \S`)
)

func main() {
	if err := check(os.Getenv("PR_TITLE"), os.Getenv("PR_BODY")); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	fmt.Println("breaking-note: ok")
}

func check(title, body string) error {
	body = comment.ReplaceAllString(strings.ReplaceAll(body, "\r\n", "\n"), "")
	if !bang.MatchString(title) && !footer.MatchString(body) {
		return nil // not breaking
	}
	paragraphs := strings.Split(strings.TrimSpace(body), "\n\n")
	last := strings.TrimSpace(paragraphs[len(paragraphs)-1])
	// Trailers may follow the footer in its paragraph: they end it.
	lines := strings.Split(last, "\n")
	for len(lines) > 1 && trailer.MatchString(lines[len(lines)-1]) && !footer.MatchString(lines[len(lines)-1]) {
		lines = lines[:len(lines)-1]
	}
	if !footer.MatchString(lines[0]) {
		return fmt.Errorf("this PR is breaking: end its description with a paragraph that starts " +
			"\"BREAKING CHANGE: \" and says what users should expect, with nothing after it. " +
			"It becomes the release notes' \"what to expect\"")
	}
	if len(strings.TrimSpace(strings.TrimPrefix(strings.TrimPrefix(lines[0], "BREAKING CHANGE:"), "BREAKING-CHANGE:"))) < 10 {
		return fmt.Errorf("the BREAKING CHANGE footer should say what users should expect")
	}
	return nil
}
