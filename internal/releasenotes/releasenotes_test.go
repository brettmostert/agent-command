package releasenotes

import (
	"bytes"
	"encoding/json"
	"flag"
	"os"
	"strings"
	"testing"
)

var update = flag.Bool("update", false, "rewrite testdata/release-notes.json, which the app's tests read too")

// The fixture's notes, as JSON: the macOS app reads this file in its tests, so a
// field renamed here fails there too.
func TestTheFixtureParsesAsTheAppReadsIt(t *testing.T) {
	md, err := os.ReadFile("testdata/CHANGELOG.md")
	if err != nil {
		t.Fatal(err)
	}
	releases, err := Parse(string(md))
	if err != nil {
		t.Fatal(err)
	}
	got, err := json.MarshalIndent(releases, "", "  ")
	if err != nil {
		t.Fatal(err)
	}
	got = append(got, '\n')
	const golden = "testdata/release-notes.json"
	if *update {
		if err := os.WriteFile(golden, got, 0o600); err != nil {
			t.Fatal(err)
		}
	}
	want, err := os.ReadFile(golden)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(got, want) {
		t.Errorf("the notes changed: run go test ./internal/releasenotes -update\n%s", got)
	}
}

func TestAReleaseHasItsChangesLinksAndBreakingNotes(t *testing.T) {
	md, _ := os.ReadFile("testdata/CHANGELOG.md")
	releases, err := Parse(string(md))
	if err != nil {
		t.Fatal(err)
	}
	if len(releases) != 3 || releases[0].Version != "0.3.0" || releases[2].Version != "0.1.0" {
		t.Fatalf("releases = %+v", releases)
	}
	r := releases[0]
	if r.Date != "2026-11-28" || r.URL != Repo+"/releases/tag/v0.3.0" {
		t.Errorf("release = %+v", r)
	}
	// A breaking note says what to expect, with its PR when it has one.
	if len(r.Breaking) != 2 || r.Breaking[0].PR != 224 || r.Breaking[0].URL != Repo+"/pull/224" ||
		!strings.HasPrefix(r.Breaking[0].Text, "The `conversations` op is gone.") || r.Breaking[1].PR != 0 || r.Breaking[1].URL != "" {
		t.Errorf("breaking = %+v", r.Breaking)
	}
	// /issues/N links become the PR's page, and the commit link goes.
	feat := r.Changes[0]
	if feat.Kind != Feature || feat.Text != "session.list replaces conversations" || feat.PR != 224 || feat.URL != Repo+"/pull/224" {
		t.Errorf("feature = %+v", feat)
	}
	// With no PR, the change links its commit. Parentheses in the text stay.
	app := r.Changes[1]
	if app.Scope != "app" || app.Text != "mark Claude rows (PAN-39)" || app.PR != 0 ||
		app.URL != Repo+"/commit/a40efe07ffb3c9bc40e8e3e7a54e5b01f0a8a970" {
		t.Errorf("scoped = %+v", app)
	}
	if r.Changes[2].Kind != Fix || releases[1].Changes[0].Kind != Performance || releases[1].Changes[1].Kind != Revert {
		t.Errorf("kinds = %+v, %+v", r.Changes, releases[1].Changes)
	}
}

// The real CHANGELOG.md, as built in: a bad edit to it fails here.
func TestTheChangelogBuiltInParses(t *testing.T) {
	releases, err := All()
	if err != nil {
		t.Fatal(err)
	}
	if len(releases) < 150 || releases[len(releases)-1].Version != "0.1.0" {
		t.Fatalf("%d releases, the oldest %s", len(releases), releases[len(releases)-1].Version)
	}
	breaking := 0
	for _, r := range releases {
		if !Plain(r.Version) {
			t.Errorf("version %q", r.Version)
		}
		if len(r.Changes)+len(r.Breaking) == 0 {
			t.Errorf("%s has no notes", r.Version)
		}
		for _, c := range append(r.Breaking, r.Changes...) {
			if c.Kind != Breaking && c.URL == "" {
				t.Errorf("%s: %q links nothing", r.Version, c.Text)
			}
			if strings.Contains(c.URL, "/issues/") {
				t.Errorf("%s: %q links an issue", r.Version, c.URL)
			}
		}
		if len(r.Breaking) > 0 {
			breaking++
		}
	}
	if breaking < 6 {
		t.Errorf("%d breaking releases, want at least 6", breaking)
	}
	v100 := Since(releases, "0.99.0")
	r := v100[len(v100)-1]
	if r.Version != "0.100.0" || len(r.Breaking) != 1 || r.Breaking[0].PR != 224 {
		t.Errorf("0.100.0 = %+v", r)
	}
}

func TestParseRefusesWhatItDoesntKnow(t *testing.T) {
	for name, md := range map[string]string{
		"nothing":            "# Changelog\n",
		"bad heading":        "## 0.1 (2026-10-30)\n",
		"no date":            "## [0.1.0](https://x)\n",
		"oldest first":       "## 0.1.0 (2026-10-30)\n### Features\n* a\n## 0.2.0 (2026-10-31)\n",
		"same version twice": "## 0.1.0 (2026-10-30)\n### Features\n* a\n## 0.1.0 (2026-10-30)\n",
		"unknown section":    "## 0.1.0 (2026-10-30)\n### Chores\n* a\n",
		"section first":      "### Features\n* a\n",
		"change first":       "## 0.1.0 (2026-10-30)\n* a\n",
		"empty change":       "## 0.1.0 (2026-10-30)\n### Features\n* ([abc1234](" + Repo + "/commit/abc1234))\n",
		"stray text":         "## 0.1.0 (2026-10-30)\n### Features\n* a\nwrapped\n",
	} {
		if _, err := Parse(md); err == nil {
			t.Errorf("%s: parsed", name)
		}
	}
}

func TestALinkInTheTextStays(t *testing.T) {
	releases, err := Parse("## 0.1.0 (2026-10-30)\n### Features\n* see the docs ([guide](https://example.com/guide))\n")
	if err != nil {
		t.Fatal(err)
	}
	if c := releases[0].Changes[0]; c.Text != "see the docs ([guide](https://example.com/guide))" || c.URL != "" {
		t.Errorf("change = %+v", c)
	}
}

func TestSinceAndCompare(t *testing.T) {
	rs := []Release{{Version: "0.10.0"}, {Version: "0.9.1"}, {Version: "0.9.0"}}
	if got := Since(rs, "0.9.0"); len(got) != 2 || got[1].Version != "0.9.1" {
		t.Errorf("since 0.9.0 = %+v", got)
	}
	if got := Since(rs, ""); len(got) != 3 {
		t.Errorf("since nothing = %+v", got)
	}
	if got := Since(rs, "1.0.0"); len(got) != 0 {
		t.Errorf("since 1.0.0 = %+v", got)
	}
	if len(rs) != 3 || rs[0].Version != "0.10.0" {
		t.Errorf("Since changed its argument: %+v", rs)
	}
	for _, c := range []struct {
		a, b string
		want int
	}{{"0.10.0", "0.9.9", 1}, {"0.9.0", "0.10.0", -1}, {"1.2.3", "1.2.3", 0}, {"1.2", "1.2.0", 0}} {
		if got := Compare(c.a, c.b); got != c.want {
			t.Errorf("Compare(%s, %s) = %d", c.a, c.b, got)
		}
	}
	for v, want := range map[string]bool{"0.103.3": true, "0.103.3-5-gabc1234-dirty": false, "v0.1.0": false, "app": false, "": false} {
		if Plain(v) != want {
			t.Errorf("Plain(%q) = %v", v, !want)
		}
	}
}

func TestTextShowsBreakingFirstAndEachLink(t *testing.T) {
	md, _ := os.ReadFile("testdata/CHANGELOG.md")
	releases, err := Parse(string(md))
	if err != nil {
		t.Fatal(err)
	}
	got := Text(releases[:2])
	want := `0.3.0 (2026-11-28)
  Breaking: what to expect
    - The ` + "`conversations`" + ` op is gone. Use ` + "`session.list`" + ` with ` + "`resumable`" + ` instead. (` + Repo + `/pull/224)
    - ` + "`acmd sort`" + ` is gone: ` + "`acmd list --sort`" + ` sorts.
  Features
    - session.list replaces conversations (` + Repo + `/pull/224)
    - app: mark Claude rows (PAN-39) (` + Repo + `/commit/a40efe07ffb3c9bc40e8e3e7a54e5b01f0a8a970)
  Fixes
    - the pane in use sets a terminal's size (` + Repo + `/pull/240)

0.2.1 (2026-11-02)
  Performance
    - daemon: snapshot without copying (` + Repo + `/pull/12)
  Reverts
    - "feat: a thing" (` + Repo + `/commit/54994246d990d15ff57a1608c09c155c1220f346)
`
	if got != want {
		t.Errorf("text =\n%s\nwant\n%s", got, want)
	}
	if Title("other") != "other" || Title(Breaking) != "Breaking" {
		t.Error("titles")
	}
}
