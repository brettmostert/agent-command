## What and why

<!-- One or two sentences. The PR title is the squash commit: use a Conventional Commit, e.g. "feat: add group picker". It's also the change's release note, which users read in the app after an update. -->

## Checklist

- [ ] PR title is a Conventional Commit (`feat:`, `fix:`, `docs:`, `chore:`, `refactor:`, `test:`, `ci:`; `!` for a breaking change)
- [ ] A breaking change ends this description with a `BREAKING CHANGE:` paragraph saying what users should expect, with nothing after it (the release notes show it)
- [ ] `make ci` passes locally
- [ ] All CI checks are green **before merging** (branch protection requires them; the release gate re-checks)
- [ ] Tests added/updated for the change
- [ ] README updated if what the app does changed
