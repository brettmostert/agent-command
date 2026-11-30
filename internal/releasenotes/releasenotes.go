// Package releasenotes reads the release notes from CHANGELOG.md, which
// release-please writes in each release PR. A change's note is its PR title. A
// breaking change's note says what users should expect: it's the PR's
// BREAKING CHANGE footer, or the title when the PR has none.
package releasenotes

import (
	"cmp"
	"fmt"
	"regexp"
	"slices"
	"strconv"
	"strings"
	"sync"

	agentcommand "github.com/brettmostert/agent-command"
)

// Repo is where the PRs and commits are.
const Repo = "https://github.com/brettmostert/agent-command"

// The kinds of change, from the changelog's sections.
const (
	Feature     = "feature"
	Fix         = "fix"
	Performance = "performance"
	Revert      = "revert"
	Breaking    = "breaking"
)

// sections maps a changelog heading to its kind of change.
var sections = map[string]string{
	"Features":           Feature,
	"Bug Fixes":          Fix,
	"Performance":        Performance,
	"Reverts":            Revert,
	"⚠ BREAKING CHANGES": Breaking,
}

// Change is one line of a release's notes.
type Change struct {
	Kind  string `json:"kind"`
	Scope string `json:"scope,omitempty"`
	// Text is inline Markdown, without the links to its PR and commit.
	Text string `json:"text"`
	// PR is the PR's number, when the change links one in this repo.
	PR int `json:"pr,omitempty"`
	// URL is the PR's page, or the commit's when there's no PR.
	URL string `json:"url,omitempty"`
}

// Release is one version's notes.
type Release struct {
	Version string `json:"version"`
	Date    string `json:"date"`
	// URL is the release's page on GitHub.
	URL string `json:"url"`
	// Breaking says what users should expect, when the release breaks something.
	Breaking []Change `json:"breaking,omitempty"`
	Changes  []Change `json:"changes"`
}

var (
	heading = regexp.MustCompile(`^## (?:\[(\d+\.\d+\.\d+)\]\([^)]+\)|(\d+\.\d+\.\d+)) \((\d{4}-\d{2}-\d{2})\)$`)
	scoped  = regexp.MustCompile(`^\*\*([^*]+):\*\* (.+)$`)
	link    = regexp.MustCompile(`\s*\(\[([^\]]+)\]\((https://[^)\s]+)\)\)$`)
	prURL   = regexp.MustCompile(`^` + regexp.QuoteMeta(Repo) + `/(?:issues|pull)/(\d+)$`)
	plain   = regexp.MustCompile(`^\d+\.\d+\.\d+$`)
)

// Parse reads release-please's CHANGELOG.md, newest release first. It refuses
// what it doesn't know, so a bad edit fails a test, not the app.
func Parse(markdown string) ([]Release, error) {
	var out []Release
	kind := ""
	for i, line := range strings.Split(markdown, "\n") {
		line = strings.TrimRight(line, " \r")
		n := i + 1
		switch {
		case line == "" || (line == "# Changelog" && out == nil):
		case strings.HasPrefix(line, "## "):
			m := heading.FindStringSubmatch(line)
			if m == nil {
				return nil, fmt.Errorf("line %d: a release heading is ## [X.Y.Z](link) (YYYY-MM-DD): %q", n, line)
			}
			v := cmp.Or(m[1], m[2])
			if len(out) > 0 && Compare(v, out[len(out)-1].Version) >= 0 {
				return nil, fmt.Errorf("line %d: %s comes after %s: the newest release is first", n, v, out[len(out)-1].Version)
			}
			out = append(out, Release{Version: v, Date: m[3], URL: Repo + "/releases/tag/v" + v, Changes: []Change{}})
			kind = ""
		case strings.HasPrefix(line, "### "):
			k, ok := sections[strings.TrimPrefix(line, "### ")]
			if !ok || len(out) == 0 {
				return nil, fmt.Errorf("line %d: unknown section %q", n, line)
			}
			kind = k
		case strings.HasPrefix(line, "* "):
			if kind == "" {
				return nil, fmt.Errorf("line %d: a change outside a section", n)
			}
			c, err := parseChange(kind, strings.TrimPrefix(line, "* "))
			if err != nil {
				return nil, fmt.Errorf("line %d: %w", n, err)
			}
			r := &out[len(out)-1]
			if kind == Breaking {
				r.Breaking = append(r.Breaking, c)
			} else {
				r.Changes = append(r.Changes, c)
			}
		default:
			return nil, fmt.Errorf("line %d: not a release, section or change: %q", n, line)
		}
	}
	if len(out) == 0 {
		return nil, fmt.Errorf("no releases")
	}
	return out, nil
}

// parseChange reads one change: an optional **scope:**, the text, then the
// links release-please adds, to the PR and to the commit.
func parseChange(kind, s string) (Change, error) {
	c := Change{Kind: kind}
	if m := scoped.FindStringSubmatch(s); m != nil {
		c.Scope, s = m[1], m[2]
	}
	commit := ""
	for {
		m := link.FindStringSubmatchIndex(s)
		if m == nil {
			break
		}
		label, url := s[m[2]:m[3]], s[m[4]:m[5]]
		if pm := prURL.FindStringSubmatch(url); pm != nil && strings.HasPrefix(label, "#") {
			c.PR, _ = strconv.Atoi(pm[1])
			c.URL = Repo + "/pull/" + pm[1]
		} else if strings.HasPrefix(url, Repo+"/commit/") {
			commit = url
		} else {
			break // a link that's part of the text
		}
		s = s[:m[0]]
	}
	if c.URL == "" {
		c.URL = commit
	}
	c.Text = strings.TrimSpace(s)
	if c.Text == "" {
		return c, fmt.Errorf("a change with no text")
	}
	return c, nil
}

var (
	once     sync.Once
	embedded []Release
	errEmbed error
)

// All is every release's notes, from the CHANGELOG.md built in.
func All() ([]Release, error) {
	once.Do(func() { embedded, errEmbed = Parse(agentcommand.Changelog) })
	return embedded, errEmbed
}

// Since is the releases newer than version, newest first. An empty version is
// all of them.
func Since(releases []Release, version string) []Release {
	if version == "" {
		return releases
	}
	return slices.DeleteFunc(slices.Clone(releases), func(r Release) bool { return Compare(r.Version, version) <= 0 })
}

// Plain says whether v is a release's version, X.Y.Z, and not a dev build's.
func Plain(v string) bool { return plain.MatchString(v) }

// Compare compares two X.Y.Z versions by number.
func Compare(a, b string) int {
	pa, pb := strings.Split(a, "."), strings.Split(b, ".")
	for i := range max(len(pa), len(pb)) {
		if c := cmp.Compare(part(pa, i), part(pb, i)); c != 0 {
			return c
		}
	}
	return 0
}

func part(p []string, i int) int {
	if i >= len(p) {
		return 0
	}
	n, _ := strconv.Atoi(p[i])
	return n
}

// Text is the releases as plain text, for a terminal, with each change's link.
func Text(releases []Release) string {
	var b strings.Builder
	for i, r := range releases {
		if i > 0 {
			b.WriteString("\n")
		}
		fmt.Fprintf(&b, "%s (%s)\n", r.Version, r.Date)
		if len(r.Breaking) > 0 {
			b.WriteString("  Breaking: what to expect\n")
			for _, c := range r.Breaking {
				writeChange(&b, c)
			}
		}
		for _, kind := range []string{Feature, Fix, Performance, Revert} {
			heading := false
			for _, c := range r.Changes {
				if c.Kind != kind {
					continue
				}
				if !heading {
					fmt.Fprintf(&b, "  %s\n", Title(kind))
					heading = true
				}
				writeChange(&b, c)
			}
		}
	}
	return b.String()
}

func writeChange(b *strings.Builder, c Change) {
	b.WriteString("    - ")
	if c.Scope != "" {
		b.WriteString(c.Scope + ": ")
	}
	b.WriteString(c.Text)
	if c.URL != "" {
		b.WriteString(" (" + c.URL + ")")
	}
	b.WriteString("\n")
}

// Title is a kind's heading.
func Title(kind string) string {
	switch kind {
	case Feature:
		return "Features"
	case Fix:
		return "Fixes"
	case Performance:
		return "Performance"
	case Revert:
		return "Reverts"
	case Breaking:
		return "Breaking"
	}
	return kind
}
