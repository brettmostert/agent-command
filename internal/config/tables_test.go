package config

import "testing"

const fpA = "SHA256:AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA"
const fpB = "SHA256:BBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBA"

func TestRemoveTables(t *testing.T) {
	text := `# my config
x = 1

[[remote.authorized_clients]]  # the laptop
name = "laptop"
# its cert from the drawer
fingerprint = "` + fpA + `"

[[remote.authorized_clients]]
name = "desk"
fingerprint = "` + fpB + `"
# hosts follow

[[remote.hosts]]
name = "studio"
`
	byFP := func(fp string) func(map[string]any) bool {
		return func(m map[string]any) bool { return m["fingerprint"] == fp }
	}
	got, n, err := RemoveTables(text, "remote.authorized_clients", byFP(fpA))
	if err != nil || n != 1 {
		t.Fatal(n, err)
	}
	want := `# my config
x = 1

[[remote.authorized_clients]]
name = "desk"
fingerprint = "` + fpB + `"
# hosts follow

[[remote.hosts]]
name = "studio"
`
	if got != want {
		t.Errorf("got:\n%s", got)
	}
	got, n, err = RemoveTables(got, "remote.authorized_clients", byFP(fpB))
	if err != nil || n != 1 {
		t.Fatal(n, err)
	}
	want = `# my config
x = 1
# hosts follow

[[remote.hosts]]
name = "studio"
`
	if got != want {
		t.Errorf("got:\n%s", got)
	}
	// Nothing matches: the text comes back as it was.
	if got, n, err := RemoveTables(text, "remote.authorized_clients", byFP("x")); got != text || n != 0 || err != nil {
		t.Errorf("no match: %d %v", n, err)
	}
	// The last table in the file.
	got, _, err = RemoveTables("[[a]]\nk = 1\n[[a]]\nk = 2\n", "a", func(m map[string]any) bool { return m["k"] == int64(2) })
	if err != nil || got != "[[a]]\nk = 1\n" {
		t.Errorf("last: %q %v", got, err)
	}
	if _, _, err := RemoveTables("[[a]]\nk = \n", "a", byFP(fpA)); err == nil {
		t.Error("a table that doesn't parse")
	}
}
