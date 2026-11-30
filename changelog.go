// Package agentcommand holds files from the repo's root that the code embeds,
// since an embed directive can't reach a parent folder.
package agentcommand

import _ "embed" // for go:embed

// Changelog is CHANGELOG.md, which release-please writes in each release PR.
// internal/releasenotes reads the release notes from it.
//
//go:embed CHANGELOG.md
var Changelog string
