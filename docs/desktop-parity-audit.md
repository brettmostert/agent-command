# Desktop UI Parity Audit: macOS Swift (`app/`) vs Cross-Platform Rust (`app-desktop/`)

Comprehensive comparison of every view, wire op, label, icon, button, shortcut, and behavior between the native macOS Swift app (`app/Sources/AgentCommand/`) and the cross-platform Rust/Rune desktop UI (`app-desktop/crates/`).

Stylistic differences are fine; labels, icons, buttons, wire contracts, and functions must match the macOS app.

> **Not complete.** A second comparison in December 2026 found about 60 bugs and missing features that this audit missed or called closed. They are tracked outside the repo and fixed in the releases after 0.135.2. Read what follows as a record of the first pass, not as proof of parity.

---

## Tier 1 — Critical Wire & Functional Bugs

| # | Area | macOS Swift (`app/`) | Rust UI (`app-desktop/`) | Fix |
|---|---|---|---|---|
| 1.1 | **Read Aloud (session latest message)** | `SessionStore.toggleReadingSelected()` calls `"inbox"` RPC with `{session_id, host, limit}` to read the newest historical message (even after handled/read); `SpeechController` gates on `supported && enabled`, tracks client-side `speakingItem` + generation counter, toggles play/stop, auto-installs when enabled, stops on quit, and exposes `speech.enabled` toggle. | Checked only live `Snapshot.inbox` + `session.transcript` (`kind == "assistant"` instead of `"reply"`), ignored `speech.enabled`, had no play/stop toggle on buttons, no long timeout on `speech.say`, and no `speech.stop` on quit. | Call `"inbox"` RPC for `session_id` (falling back to transcript `"reply"`), add client-side `speaking_item` + generation tracking + long `speech.say` timeout, add `speech.enabled` toggle (`config.set`), auto-install, stop on quit, toggle play/stop everywhere. |
| 1.2 | **Inbox mutations (`inbox.read`, `inbox.dismiss`)** | Sends `mutate` with `items: [{id, host}]` and `flag: read`. | Sent flat `{id, host, read}` instead of `items` array. | Match exact `Mutation` shape (`items: [{id, host}]`, `flag`). |
| 1.3 | **Changes / Diff viewer wire bugs** | Fetches file list via `session.diff`, then fetches per-file hunks via `session.diff` with `path`; handles line kinds `"add"`, `"delete"`, `"note"` (`\`), `"context"`; maps `"conflicted"` -> `"!"`; gates on `session.can(.diff)` / `session.can(.explain)`. | Never passed `path` to load hunks; matched `"del"|"remove"` instead of `"delete"` and missed `"note"`; mapped `"conflict"` instead of `"conflicted"`; clipped long diff lines; lacked file count summary (`N files +X -Y`) and capability gating. | Fetch per-file hunks on open + file click, handle `"delete"` and `"note"` + `"conflicted"`, wrap long diff lines, add summary & capability gating. |
| 1.4 | **Transcript wire bugs** | Handles entry kinds `"prompt"`, `"reply"`, `"tool"`, `"result"`, `"note"`; pairs `"tool"` with matching `"result"` via `tool_id`; resets on `conversation` change; shows running/failed/duration, agent title, `"Cut: it was longer."`, and per-tool `"Open sub-agent"`. | Matched `"user"`/`"assistant"` (sending real messages into `ToolGroup`), rendered tool calls & results unpaired, ignored `conversation`, reused static key `"tr-fold-toggle"`. | Parse `"prompt"`, `"reply"`, `"tool"`, `"result"`, `"note"`, pair tool+result by `tool_id`, fix unique keys, show agent title, `note` rows, `Cut` indicator, and per-tool sub-agent links. |
| 1.5 | **Editor & Remote Settings wire values** | `editor.preset`: `""` (`Ask the first time`), `"vscode"`, `"cursor"`, `"zed"`, `"idea"`, `"custom"`; `editor.run_in`: `"background"` / `"tab"`; `editor.target`: `"cwd"` / `"git_root"`; `remote.host.listen`: `"localhost"` / `"all"`. | Sent `"code"`, `"nvim"`, `"terminal"`, read-only `editor.target`, free-text `remote.host.listen`, missing `remote.host.port` & `remote.host.port_fallback`. | Match exact daemon config values and add interactive pickers for all fields. |
| 1.6 | **Session filtering, Stopped Resume & Disconnected Remote Host** | Filters to `kind == "hosted"`; resumes `paused`/`finished` via `resume` with `targets: [{id, host}]`; detects disconnected Remote host and offers `"<host> is disconnected. Click to connect it"`. | Included non-hosted sessions; missed `paused` and `targets` payload; did not detect disconnected Remote hosts on panes. | Filter hosted sessions (when `kind` is set), send `targets` on `resume`, handle `paused`, and show Remote host reconnect prompt on panes. |
| 1.7 | **Resume Browser live discovery** | Queries daemon resumable sessions across hosts (`session.list` with `resumable: true`), provides `Where` host filter (`All`/`Local`/`Remote`/`<host>`), and warns before resuming a live agent. | Filtered only `Snapshot.sessions`, no `Where` filter UI, no live-agent confirmation. | Query daemon `session.list` (`resumable: true`), add `Where` filter pills, and confirm before resuming live agents. |
| 1.8 | **Scheduled Jobs visual schedule builder & detail split** | Separate read-only Job Detail + Edit Form; controls for `every`, `hour`/`minute`, `week_days`, `month_days`, `description`, harness/workspace/group pickers, inline prompt file read/write (`job.prompt.read`/`job.prompt.write`), delete confirmation, unique run-row keys. | Always opened edit form; no controls for `every`/time/weekdays/monthdays; missing description/harness/workspace/group pickers, prompt file read/write, delete confirmation; duplicate `"sched-run-open"` key. | Add full schedule detail controls, description/harness/workspace/group pickers, prompt file read/write, delete confirmation, and unique keys. |

---

## Tier 2 — Status Bar, Sidebar, Pane Header, Terminal & Command Palette Parity

### 2.1 Status Bar (`StatusBar.swift` vs `status_bar.rs`)
- **Left side:**
  - Clickable Warnings triangle (`⚠`, yellow if undismissed, dim if all dismissed) toggling an inline **Warnings popover** listing all warnings (including dismissed with `"Show again"` + Fix + Dismiss) instead of a top banner.
  - Session summary matching `StatusSummary.parts`: bold blue `"N needs you"` (`waiting` + `error`) · dim `"M busy"` (`busy` only), hidden when empty.
  - Selected session `statusLine` when `!inbox_open` and `status_detail` is present.
  - Speech setup progress (`Setting up speech N%` + bar) and `Upgrading acmd…` indicator.
  - Inline Speech failure warning (`⚠ <reason>`, click clears/stops).
- **Right side:**
  - Read Aloud icon button (`🔊` / `⏹`) shown only when `speech.is_enabled() && !inbox_open && selected_is_agent`, with dynamic shortcut tooltip.
  - Popup Bell button (`🔔` / `🔕`) opening an inline **Popup & Speech menu popover** with: `Popup on`, `Speech on`, `Read messages aloud in the popup`, `Popup style` (`Window that can go behind` / `Always on top, dimmed`), and `Opens for` (`Questions, permissions and errors` / `Everything, including finished turns` / `Only when I ask`).
  - Inbox layout buttons (`Columns` / `Stacked`) shown when Inbox is open, with Inbox rendered **above** the status bar so the status bar stays visible.
  - `Scheduled` (or bold red `Scheduled N failing` when jobs are failing) with dynamic shortcut tooltip.
  - `Inbox` (or bold blue `Inbox N` for unread count) with dynamic shortcut tooltip.
  - Update available button (`⬆`, opens `update.url`) when `snapshot.update.latest` is set.
  - App version (`vX.Y.Z` / `dev`).

### 2.2 Sidebar (`SidebarView.swift` / `SidebarStripView.swift` vs `sidebar_view.rs`)
- **Header & pickers:**
  - Host filter (`all ▾` / `local ▾` / `remote ▾` / `<host> ▾`) whenever remote hosts exist.
  - Sort label `"Status"` (not `"Urgency"`) + `Ascending`/`Descending` toggle + quick creation actions (`New Group…`, `New Folder…`, `New Fan-out…`, `New Workspace…`).
  - Context-aware empty state (`"none"`, `"none in <workspace>: N in all workspaces"`).
- **Rows & hierarchy:**
  - Workspace header: click selects workspace (for `⌘N`), chevron collapses, 2nd line `<path> · <description>`, collapsed-only urgent text (`waiting`/`error`/`done`).
  - Group header: apply `GroupColor` to icon & title, folder `path` 2nd line, `focused` badge, `MutedMark` (`⊘`), collapsed-only urgent text, click selects group + chevron collapses.
  - No-Group header: host-aware title + session count.
  - Session row: per-session unread inbox count (blue number) / unseen dot, scheduled clock indicator (`◷`), remote shared badge, child session disclosure `▸`/`▾`, `isVisible` split highlight, `isClosed`/disconnected dimming, multi-mark `x` indicator, `1–9` focus digits, and clickable sub-agent rows opening sub-agent transcripts.
  - Archived section: hierarchical workspace → group → sessions with `Unarchive`, `Delete…`, and `Clear Archive…` actions.
  - **Sidebar footer:** inline red problem message + clickable `commands` (`⇧⌘P`) row.
- **Collapsed 48pt strip:** status-differentiating glyphs (`?`, `!`, `▸`, `…`, `✓`, `‖`, `■`, `–`, `$`), scrollable buckets, and bottom red warning triangle on problem.
- **Persistence & focus:** persist `SidebarOptions` in `DesktopPrefs`, load/save `PaneSets` via `layout`/`layout.set`, and send `session.seen` when focusing a session pane.

### 2.3 Pane Header, Splits & Terminal (`SessionMarks.swift` / `PaneView.swift` vs `pane_view.rs`)
- Pane header matches macOS fields: `[SessionMark] [displayName] [statusLine] [harnessTitle] [description?] [Spacer] [acmd <last8> (click copies & flashes "copied")] [<agent> <last8> (click copies)] [~ cwd]` + header tooltip `session.details` + quick buttons (`≡` Transcript, `◫` Split Right, `×` Close).
- Empty pane text: `"Pick a session, or press ⌘N or ⌘T for a new one"` (OS-appropriate shortcut).
- Split Right/Down spawns a new session via daemon (`new`/`remote.new` with `set_with`) and supports `Split with Agent` / `Split…`.
- Side-by-Side uses marked sessions (≥2) or selected fan-out group, and auto-exits when reduced to 1 pane.
- Terminal supports `⌘V` paste (`acmd_vt::encode_paste`), `⌘C` copy, and `⌘K` clear screen.

### 2.4 Command Palette & Shortcuts (`Palette.swift` / `Keymap.swift` vs `palette.rs` / `keymap.rs`)
- Remove duplicate `Read the latest message aloud`; add `Turn speech on` / `Turn speech off`.
- `Turn popup on` / `Turn popup off` toggles `popup_enabled` (auto-popup on/off).
- Add missing commands: multi-select `N sessions` section, `Move out of set`, `New group…`, `New folder…`, `New workspace…`, `Archive group…`, `Make folder/group`, `Focus sidebar`, all 6 split variants, `Scroll to top`/`Scroll to bottom`/`Select all`/`Paste` with shortcuts, `Workspace links`, exact macOS labels/sections, sticky section headers + `SessionMark` on `Go to` rows + `⌃J`/`⌃K` nav.
- Align macOS default shortcuts with `Keymap.swift` (`⌃⌘O`, `⌃⌘A`, `⌥⌘N`, `⇧⌘O`, `⇧⌘E`, `⌘R`, `⇧⌘⌫`, `⌥⌘I`, `⌃⌘H/J/K/L`, `⌃⌘=`, `⌃⌘↓/↑`, `⌘Q`) and fix `EditBold` vs `ToggleSidebar` clash.

---

## Tier 3 — Inbox, Reply Popup, Settings (All 12 Sections), Workflows & Upkeep

- **Inbox:** render above Status Bar, load daemon `"inbox"` history with pagination, wire keyboard shortcuts (`↑/↓`/`j/k`, `1–9`, `d`, `u`, `g`, `r`, `x`, `Tab`, `⌘↩`), add `answerable()` gating & blocked status text, kind icons, relative ages, hide Speak/Dismiss on prompt items, toggle play/stop on `Read Aloud`, add footer hint bar.
- **Reply Popup:** add left Queue list, add `Dismiss` button, multi-line composer, fix `PopupOpens::NeedsYou` kind filter (`question`/`permission`/`error`), auto-open only when main window is unfocused & `popup_enabled` is true, auto-close when queue empties, toggle play/stop on `Read Aloud`, match labels (`1 of N`, `Go to session`, `Nothing to deal with.`).
- **Settings (all 12 sections):**
  - *General:* `1 day`, `90 days` archive choices; disabled `Show Them Again` when empty.
  - *Harnesses:* interactive Add / Remove / Make Default / No Default / Edit Name, Command, Args, ConfigDir (`harness.add`, `harness.update`, `harness.remove`).
  - *Notifications:* interactive `done_min_duration`, `cooldown`, `notify.sound` controls; disable children when `notify.enabled` is off.
  - *Reply Popup:* master `Reply popup` on/off toggle, all 3 `Opens for` pills, exact macOS labels, disable Auto Read Aloud when speech is off.
  - *Read Aloud:* master `Read aloud` (`speech.enabled`) toggle, setup progress + failure + `Try Again`, interactive Voice picker from `settings.voices`, `0.5×–2.0×` speed controls, `"Play a Sample"`.
  - *Scheduled Jobs:* `wake == nil` notice & `wake.error` display.
  - *Remote:* `Status` line, `Localhost`/`All interfaces` picker, `Port` + `port_fallback`, `Add Client…` / `Drop Connections` / `Copy Fingerprint`, `Connected clients` section, Tailscale `error`/`auth_url` Sign In/`key_expiry`, Add Host fingerprint pinning, 5s polling while open.
  - *Appearance:* Font family selector, `8–32 pt` range, `"Use the Defaults"`.
  - *Keyboard:* `"Can't be changed here"` fixed shortcuts section, single-key & F1–F12 recording, disabled `Reset All` when unchanged.
  - *Editor:* exact daemon presets (`""`/`vscode`/`cursor`/`zed`/`idea`/`custom`), `background`/`tab`, `cwd`/`git_root`, placeholder hint.
  - *Web UI:* `Open` & `Copy` URL buttons, SSH tunnel hint.
  - *Advanced:* `Check` (`doctor`) & `Repair` (`init`) with inline monospace report output + `Open` / `Reveal` for `config.toml` and `ghostty.conf`.
- **Remote Hosts Browser:** host status guidance, `Copy Your Fingerprint` when pending, mismatch comparison, `needs you` badge, 5s auto-refresh.
- **Onboarding, Release Notes, Report & Tray:**
  - *Onboarding:* auto-open on `setup.offer`, show daemon `title`/`detail`, wake checkbox, `"Set Up"` / `"Not Now"`.
  - *Release Notes:* load bundled `release-notes.json` at launch, auto-popup on version bump, `"NEW IN THIS VERSION"` / `"EARLIER VERSIONS"` headers, `BREAKING` badge + `"What to expect"`, clickable PR/version links, `scope:` prefix, `"Don't show again"` + `"Close"`.
  - *Report:* auto-copy full body to clipboard when `page.cut == true`, `Cancel` button, `⌘↩` submit, privacy notice, `"Include the last 200 lines of the daemon log"`, `"Continue on GitHub"`, multi-line return support.
  - *Tray:* add `Scheduled Jobs`, `New Session…`, `Settings…`, `Keyboard Shortcuts`, `Reply Popup` on/off toggle, live tray show/hide.

---

## Tier 4 — Post-Audit Verification (`v0.130.0` Parity Sweep)

All Tier 1–3 items and `v0.130.0` features were audited file-by-file against the native macOS Swift app (`app/Sources/AgentCommand/`) and verified with `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, and the headless Rune scenes there were then (0 layout warnings):

- **Changes panel (`v0.129.0` + `v0.130.0`):** unified branch+uncommitted diff view with Flat/Folders tree, yellow uncommitted dots & 3px left diff stripe, worktree switcher dropdown (`Diff.worktrees`, `DiffRequest.worktree`, `ExplainRequest.worktree`), per-line row layout so wrapped diff lines never misalign, `Copy` path button, error display, generation guard against stale responses, and `explain` capability gating.
- **Wire contracts:** aligned `session.rename`, `session.archive`, `session.purge`, `ClearArchive`, `folders.list`, `remote.new`, `remote.scope`, `remote.revoke`, `remote.hosts.add` (with fingerprint), `remote.tailscale.enable` / `remote.tailscale.logout`, `job.save` / `job.check` (visual schedule form + `Once` date split + preserved `settings`), `speech.install` on voice change, `session.list` (`resumable: true, archived: true`), and `keys.set` (`{sections, fixed}` format for `acmd keys`).
- **Sidebar, panes & terminal:** `SidebarOptions` & custom keybindings persisted in `DesktopPrefs`; pane sets prune gone sessions on snapshot; clicking any pane syncs `selected_session`, presence, `session.seen`, and Changes; split divider drag clamped to `0.1..=0.9`; terminal attach retries for 2s on startup race and resizes VT immediately; paste avoids raw bracketed-paste escapes when the app didn't enable mode 2004; status dot colors match macOS (`busy`/`starting` yellow, `waiting` blue, `done`/`running` green, `paused`/`finished` dimmed).
- **Inbox, Reply Popup, Settings & Upkeep:** Inbox merges live queue + daemon history with `"Load more…"` pagination, chronological Session thread order, `is_item_answerable` gating, and quick keys (`1–9`, `u`, `d`, `g`, `x`); Reply Popup syncs drafts on queue click; Settings removes duplicate fixed-key blocks, sends `""` for Silent sound, adds Harness kind (`Claude`/`Antigravity`), Edit, No Default, and Tailscale Sign Out; Scheduled Jobs keeps loaded prompt file editable; Onboarding applies wake checkbox on Set Up; tray show/hide updates live; Windows autostart writes `HKCU\...\Run`; `--session <id>` CLI arg opens a session directly.
- **Shortcuts:** wired `⌘Q` Quit, `EditBold`/`EditItalic`/`EditCode`/`EditTogglePreview`, `ListMarkSession`/`ListClearMarks`, `InboxNext`/`InboxPrev`/`InboxDismiss`/`InboxToggleRead`, `ScheduledNewJob`/`ScheduledRunNow`, and split global vs editor-local lookup so `⌘B`/`⌘I`/`⌘E` don't hijack text editing.

### Remaining Rune / Platform Limits (Tracked for Phase 7 / Follow-ups)

These are real toolkit or platform limits (not omissions) documented honestly for Phase 7:
1. **Separate OS windows / non-activating floating panels:** Rune currently runs a single main window; Inbox, Reply Popup, Settings, Scheduled Jobs, and Report render as full-featured modal/panel overlays rather than independent OS windows (`NSPanel` floating over fullscreen apps).
2. **Global OS hotkeys (`RegisterHotKey` / `CGEventTap`):** shortcuts work while the app window is focused; system-wide hotkeys while backgrounded require a platform hotkey crate in Phase 7.
3. **Native OS menu bar (`NSMenu` / `Win32 HMENU`):** all commands are reachable via the Command Palette (`⇧⌘P`), toolbar buttons, tray menu, and keyboard shortcuts; native OS menu bar integration awaits Rune window-menu hooks.
4. **Terminal mouse text selection & scrollback mouse-wheel:** `libghostty-vt` renders the live screen, keyboard navigation, and clipboard copy/paste (`⌘C`/`⌘V`), while Rune's custom draw surface does not yet expose drag-select cell highlights or scrollback viewport dragging.
5. **macOS-only Speech Engine (`acmd-speech`):** Read Aloud works on macOS via the daemon's `acmd-speech` helper; Windows and Linux cleanly hide or note unsupported speech until a cross-platform TTS engine is added.

