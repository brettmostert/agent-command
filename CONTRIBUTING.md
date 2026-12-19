# Contributing

## Workflow

- `main` is always releasable. Every change goes through a pull request and is **squash-merged**.
- The **PR title becomes the commit message** and must be a [Conventional Commit](https://www.conventionalcommits.org/): `feat:`, `fix:`, `perf:`, `refactor:`, `docs:`, `test:`, `build:`, `ci:`, `chore:`, `revert:`. The subject, after the colon, must start with a lowercase letter, even when its first word is a name: write `docs: the README's install section`, not `docs: README install section`, and `fix: acmd init on WSL2`, not `fix: Init on WSL2`. A scope is optional (`fix(remote): …`). Mark breaking changes with `!` (`feat!: …`). The `pr-title` check validates all this; after `gh pr edit <n> --title …` or `--body …`, it runs again by itself.
- **Release notes come from `CHANGELOG.md`.** The app shows them after an update, under Help → Release Notes, and `acmd release-notes` prints them. A change's note is its PR title, so write the title for users. A breaking PR also ends its description with a paragraph that starts `BREAKING CHANGE: ` and says what users should expect: what's gone, what replaces it, and what they must do. Nothing goes after it, not even the "Generated with" lines, or it becomes part of the note. The squash commit takes the description, release-please puts the footer in the changelog's breaking section, and the release notes show it as "What to expect". The `pr-title` check fails a breaking PR without it (`scripts/breaking-note`). Fix an old entry by editing `CHANGELOG.md`: release-please only adds new ones above it, and `go test ./internal/releasenotes` checks the file still parses.
- Run `make ci` before pushing. CI runs the same targets. Run `scripts/build-ghostty.sh --prebuilt` (or `scripts/build-ghostty.sh`) once first, and `make ci` runs the libghostty and app tests too.
- Run `make hooks` once per clone: a `pre-push` git hook then runs `make lint` and `make test` (about 20 s) before every push, and stops the push if either fails. To push work in progress so it isn't lost (onto a branch or draft PR), `SKIP_CHECKS=1 git push` (or `git push --no-verify`) skips the checks once. Use it sparingly: CI still runs every check on the PR.
- **All checks must be green before merging.** Branch protection on `main` enforces it, and the release gate re-runs everything before publishing anything.

## Trying a branch on your own sessions

On macOS, `scripts/try-local.sh on` runs the checkout you're in on your own database and sessions. It builds the app and acmd, labelled with Homebrew's version so your agents' hooks don't see a version mismatch. It keeps a copy of Homebrew's acmd and puts the build in its place, restarts the daemon service, then quits the installed app and opens the new one from `dist/`. `--no-build` uses what's already in `dist/`. `scripts/try-local.sh off` puts Homebrew's acmd back, restarts the daemon and opens the installed app; with no copy kept, it runs `brew reinstall acmd`. `scripts/try-local.sh status` says which acmd is in place. Your sessions keep running across each restart.

A second daemon beside the real one can't do this. Your agents' hooks report to the daemon they started under, your sessions belong to it, and two daemons on one database would both act on them. `ACMD_STATE_DIR`, `ACMD_CONFIG_DIR`, `ACMD_RUNTIME_DIR` and `ACMD_BIN` (with the app's `--new-instance`) give a separate sandbox instead, with its own database.

The new acmd runs every new session, and the agents' hooks, until you switch it off. A `brew upgrade acmd` meanwhile puts Homebrew's back, and the script then forgets the copy it kept.

## CI (`.github/workflows`)

| Workflow | When | What |
|---|---|---|
| `ci.yml` | Every PR | On Ubuntu: `make lint` and `make vuln` for the macOS build (`CHECK_GOOS=darwin`), `make test-web` (the web UI's types, tests and coverage gate, in the `lint` job, which is required), `make vuln-web`, `make secrets`, `make fuzz`, and the `linux` job, which also scans the Linux build with `make vuln`. `linux (debian)` and `linux (arch)` build and test in containers of those two distributions, with their own C compiler and libraries: they report, and aren't required. On a Mac: the speech engine, and `make test` → `make test-vt` → `make check-cask` → build and sign `Agent Command.app`. `desktop` runs across macOS, Linux and Windows to lint, test, enforce >= 80% coverage on the Rust logic crates, and audit all 16 headless Rune UI scenes |
| `pr-title.yml` | PRs, and when one is edited | Conventional Commit title check, and a breaking PR ends its description with a `BREAKING CHANGE:` footer |
| `codeql.yml` | Daily at 01:00 South African time (23:00 UTC), and by hand | CodeQL scans the Go (once as macOS builds it and once as Linux does), Swift, web UI and workflow code, into the repo's Security tab. Not on PRs or pushes: the Swift scan holds a Mac runner for 25 to 60 minutes, mostly the build under CodeQL's tracer (which runs under Rosetta, hence the arm64 target), so a finding shows the morning after the merge. Swift builds the app on the prebuilt Ghostty libraries and the speech helper with MLX, with findings in its dependencies (`.build/`) left out. It replaces GitHub's default setup, which must stay off for it to upload, and it isn't a required check |
| `ghostty-watch.yml` | Mondays | Opens an issue for a newer Ghostty release, or an advisory not in `.github/ghostty-advisories-reviewed.txt`. Dependabot can't watch Ghostty, as `scripts/build-ghostty.sh` pins it |
| `vuln-weekly.yml` | Mondays | `make vuln` for the macOS and Linux builds, and `make vuln-web`, so an advisory published while nothing is being pushed is still seen. Opens an issue if a scan fails |
| `ghostty-archive.yml` | By hand, once per Ghostty version | Builds the Ghostty libraries from source on a clean runner, attests them, and publishes them as a release here named `ghostty-<commit>-r<run>`. The run's summary prints the lines for `scripts/ghostty-prebuilt.pin` |
| `release.yml` | push to `main` | release-please; on a release, three jobs side by side: `gate` (`make ci`, which includes the libghostty and app tests, and `make fuzz`, with no secrets), `build` (build and sign the app from source, with the prebuilt Ghostty libraries, pack acmd's macOS archive for the formula from it, and attest both) and `build-linux` (on amd64 and arm64: build libghostty-vt from source, run `make test-vt`, build acmd as one static binary, and attest its archive). Then `publish` releases the app and the archives to the public tap, commits the cask and the formula, checks the downloads against them, and publishes the release. `failed` marks the draft release if any of them fails |

Workflows run on GitHub-hosted runners: `macos-26` for what needs a Mac (the app, the speech engine, signing), `ubuntu-latest` for the rest. GitHub runs only a few Mac jobs at a time, so a check that can run on Ubuntu does: `make lint CHECK_GOOS=darwin` and `make vuln CHECK_GOOS=darwin` check the macOS build from there. The repo is public, so they're free, and a PR from a fork never runs on anyone's own machine. `.github/actions/macos-tools` sets up Go, Zig and Xcode's Metal toolchain, and caches the Ghostty build and the speech helper (`SPEECH_CACHE`, keyed on its sources, the Makefile and Xcode's version, which saves about 10 minutes of building MLX). With its `cache` input set to `"false"`, as the release's `build` job does, nothing is restored from a cache: Go and the speech helper are built from source. With `ghostty: "prebuilt"`, the Ghostty libraries are the ones `ghostty-archive.yml` published, downloaded and checked against the SHA-256 in `scripts/ghostty-prebuilt.pin`. The release's `gate` and `build` jobs and CI's `macos` job use them, so a release ships no library from a cache, and the checks run against what ships. CodeQL uses them too. The `linux` jobs still build Ghostty, with the cache, and don't cache Zig: its cache saved about 400 MB under a new key every run, and filled the repo's 10 GB. CI skips the release PR and release commits, since the release gate runs every check on that commit. A PR counts as the release PR only if it is a branch of this repo named `release-please--…`, opened by the release App (`brettmostert-release[bot]`). The branch name alone doesn't skip anything, and renaming the App means updating that name in `ci.yml`. `main` needs a PR, and `lint`, `swift`, `vuln`, `fuzz`, `macos` and `pr-title` must pass. Dependabot's titles start with `chore` or `ci`, so merging one doesn't make a release: it ships with the next `fix` or `feat`.

## Releases

1. Merge PRs with Conventional Commit titles.
2. release-please keeps a PR titled `chore(main): release X.Y.Z` up to date, with the version bump and `CHANGELOG.md`. The changelog is the release notes: the app's build puts them in the app, and the release checks they start with the new version.
3. Merge it. The `release` workflow tags `vX.Y.Z` and creates the GitHub Release as a draft. It runs the gate, and builds and signs the app. It builds acmd for Linux too. Then it publishes the public tap release `agent-command-vX.Y.Z` (the app's zip and acmd's three archives), updates `Casks/agent-command.rb` and `Formula/acmd.rb` in [brettmostert/homebrew-tap](https://github.com/brettmostert/homebrew-tap), and checks that what Homebrew downloads matches them. Publishing the draft release is the last step, so a published release can always be installed.
4. If a job fails, the release stays a draft, titled `[FAILED] vX.Y.Z`. A note at the top of it links the run and says whether the tap release and the cask were published. If the cause was outside the code (a runner, the network, a setting), use **Re-run failed jobs** on that run: each job is safe to run again, and the build it publishes is the one already attested. Don't use **Re-run all jobs** once the tap release is published: it builds a different zip, which the tap release can't take. If the code needs a fix, delete the draft and ship the fix as the next patch version. The tag stays. Never move or reuse tags.
5. If a published release is bad and the fix will take a while, roll the cask back: in [brettmostert/homebrew-tap](https://github.com/brettmostert/homebrew-tap), revert the commit `agent-command X.Y.Z` on `main` and push it. The earlier zips stay on the tap, so the reverted cask installs the previous version again. This only helps people who haven't upgraded yet: Homebrew doesn't downgrade an installed cask when its version goes down. They get the fix with the next patch version, which is still the way out.

The install scripts, `scripts/install.sh` and `scripts/install.ps1`, aren't part of a release. People run them from `main`, and they install the tap's latest release, from its `checksums.txt`. A change to them is live once it merges, so it must work with the release that's out. `test/install` runs them against a fake tap release.

Versioning is SemVer. Before 1.0, `feat` bumps the minor version and `fix` the patch. Breaking changes bump the minor version too.

## One-time repository setup

The release App, `brettmostert-release` (`RELEASE_APP_CLIENT_ID` repository variable, `RELEASE_APP_PRIVATE_KEY` secret), opens release PRs, creates tags and releases, and publishes to the tap. Each job asks for a token with only what it needs: `contents` and `pull-requests` write on this repo for release-please, and `contents` write on the tap for publishing. Anything else on this repo uses the job's own `GITHUB_TOKEN`.

The three secrets, `ACMD_SIGNING_P12`, `ACMD_SIGNING_PASSWORD` and `RELEASE_APP_PRIVATE_KEY`, are in the `release` environment, which only `main` can deploy to. They aren't repository secrets. The `release-please`, `build` and `publish` jobs use that environment. `gate` doesn't, so the tests never run where the secrets are.

Tag rulesets block moving and deleting tags, and let only the release App create them: `v*` here, and `agent-command-v*` in the tap. The tap's `main` blocks deletion and force pushes. Immutable releases are on in the tap, so a published tap release's assets can't change; the workflow uploads them before it publishes.

Actions settings allow only GitHub's own actions, `mlugg/setup-zig`, `googleapis/release-please-action` and `amannn/action-semantic-pull-request`, and each must be pinned to a full commit SHA, with its version in a comment after it.

Releases are signed with one long-lived self-signed certificate, because the project has no Apple Developer account. Create it once with `scripts/create-signing-cert.sh`, and store the results as the `ACMD_SIGNING_P12` and `ACMD_SIGNING_PASSWORD` secrets in the `release` environment. `scripts/import-signing-cert.sh` imports it for a release; CI's `macos` job runs the same script with a throwaway certificate on every PR, so a release is never the first time signing runs on a fresh runner. `scripts/build-ghostty.sh` keeps its result in `~/.cache/agent-command/ghostty`, which CI caches. It rebuilds when the release, tools or script change, and deleting that folder forces a rebuild.

To move to a new Ghostty, or change how the libraries are built: change `TAG` and `COMMIT` (or the build) in `scripts/build-ghostty.sh` on a branch, run the `ghostty-archive` workflow on that branch (`gh workflow run ghostty-archive.yml --ref <branch>`), and put the three lines from its summary in `scripts/ghostty-prebuilt.pin` in the same PR. Until the pin file matches, CI's `macos` job fails. The archive's releases are immutable: a new build is a new release, never a replaced one.

## The web UI

`app-web` is the web UI: Svelte and TypeScript, built by Vite. `make web` builds its page into `internal/web/dist`, which acmd embeds; `make build` and `make app` run it first. The built files aren't committed. acmd builds without Node too, and its web UI then says it has no page, but a release can't: `scripts/check-web.sh` fails the packing of an acmd without one.

- `npm run dev`, in `app-web`, serves the page at `http://localhost:7435` with live reload. It passes its requests to the daemon's web UI, at port 7434 or `ACMD_WEB`'s.
- `make test-web` checks its types, runs its tests, and enforces 80% coverage of `src/lib`.
- `make vuln-web` scans the packages that end up in the page.
- `src/lib/wire.gen.ts` is generated from the wire's schema: run `npm run types` after a change to it. `make test-web` fails when it's out of date.
- `npm ci --ignore-scripts` installs exactly what `package-lock.json` names, and runs none of the packages' own scripts. Dependabot proposes updates weekly, a week after they're published. The licences of the packages in the page are served at `/licenses.txt`.

## The cross-platform desktop UI (`app-desktop/`)

`app-desktop/` is Agent Command's native cross-platform desktop app (built in Rust with Rune and `libghostty-vt`) for macOS, Linux and Windows.

- `make desktop-wire` regenerates `app-desktop/crates/acmd-wire/src/wire_gen.rs` from the daemon op catalog schema (`go run ./scripts/gen-rust-wire`).
- `make lint-desktop` verifies every Rune crate shares one pinned commit (`scripts/check-rune-pins.sh`), checks wire codegen drift, and runs `cargo fmt --check` and `cargo clippy -- -D warnings`.
- `make test-desktop` runs all Rust workspace tests and enforces >= 80% line coverage across `acmd-wire`, `acmd-ipc` and `acmd-core` via `scripts/desktop-coverage.sh`.
- `make test-desktop-ui` audits all 16 built-in headless Rune scenes (`scripts/test-desktop-ui.sh`) and fails on any layout warning.
- `make desktop` builds `./dist/agent-command-ui` (`release-thin` profile), `make app` packages and signs macOS `./dist/Agent Command.app`, and `scripts/pack-desktop.sh` packages desktop release archives for macOS, Linux and Windows.

## Tool versions

Pinned in the `Makefile` (`make tools` installs them into `./bin`). zizmor isn't a Go tool, so `scripts/install-zizmor.sh` pins its version and the SHA-256 of each platform's download. `make lint` runs actionlint and zizmor on the workflow files (`make workflow-check`): actionlint for syntax and expressions, zizmor for security habits, with its settings in `.github/zizmor.yml`. A finding that is accepted on purpose has a `# zizmor: ignore[rule]` comment on its line, with the reason above it. GitHub Actions are pinned to commit SHAs and updated weekly by Dependabot.
