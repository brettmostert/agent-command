# Changelog

## [0.3.0](https://github.com/brettmostert/agent-command/compare/v0.2.1...v0.3.0) (2026-11-28)


### ⚠ BREAKING CHANGES

* The `conversations` op is gone. Use `session.list` with `resumable` instead. ([#224](https://github.com/brettmostert/agent-command/issues/224))
* `acmd sort` is gone: `acmd list --sort` sorts.

### Features

* session.list replaces conversations ([#224](https://github.com/brettmostert/agent-command/issues/224)) ([32a05e1](https://github.com/brettmostert/agent-command/commit/32a05e15e6a3f7db9ebbd2f9d917310f0ae6d0f6))
* **app:** mark Claude rows (PAN-39) ([a40efe0](https://github.com/brettmostert/agent-command/commit/a40efe07ffb3c9bc40e8e3e7a54e5b01f0a8a970))

### Bug Fixes

* the pane in use sets a terminal's size ([#240](https://github.com/brettmostert/agent-command/issues/240)) ([ce9faeb](https://github.com/brettmostert/agent-command/commit/ce9faeb17ff7fd74afd9c4daf3f2b82a39394e13))

## [0.2.1](https://github.com/brettmostert/agent-command/compare/v0.2.0...v0.2.1) (2026-11-02)


### Performance

* **daemon:** snapshot without copying ([#12](https://github.com/brettmostert/agent-command/pull/12))

### Reverts

* "feat: a thing" ([5499424](https://github.com/brettmostert/agent-command/commit/54994246d990d15ff57a1608c09c155c1220f346))

## 0.1.0 (2026-10-30)


### Features

* bootstrap walking skeleton ([515fb36](https://github.com/brettmostert/agent-command/commit/515fb36942770b0ff45985fe34516750e28e4fe8))
