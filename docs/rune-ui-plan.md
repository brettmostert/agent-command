# Cross-Platform Desktop UI Plan (Rust + Rune + `libghostty-vt`)

This document plans a single native desktop UI for **Agent Command** (`acmd`) on **macOS, Windows, and Linux**, built in Rust with **Rune** (`anomalyco/rune`) and **`libghostty-vt`**.

It targets full feature parity with the current macOS Swift app (`app/`), runs as a parallel build in `app-desktop/` until stable, and pairs with a unified installer that lets users choose **Headless**, **Client only**, or **Both**.

---

## 1. Goals & Guiding Decisions

- **One native desktop codebase:** Replace the macOS Swift app (`app/`), the Go GTK4/VTE Linux UI (`internal/linuxui/`, `cmd/agent-command-ui/`), and the older Zig GTK4 scaffold (`app-linux/`) with one Rust workspace at `app-desktop/` supporting macOS, Windows, and Linux.
- **Parallel build, zero disruption:** Keep `app/`, `internal/linuxui/`, `app-linux/`, `app-web/`, and `internal/tui/` untouched while `app-desktop/` is built. Cut over and retire the old native UIs only after `app-desktop/` reaches verified parity and stability. `app-web/` (browser UI) and `internal/tui/` (terminal/SSH UI) stay.
- **100% macOS feature parity:** Every user-facing feature in [features.md](features.md) and `app/` is accounted for. Where an OS or daemon limit prevents identical behavior, the plan documents the exact limit and fallback rather than dropping the feature silently.
- **Single daemon architecture unchanged:** The desktop UI never reads or writes `config.toml` directly and never spawns agent processes directly. All state, settings, hooks, schedules, Remote sessions, diffs, transcripts, and Read Aloud run through the local Go `acmd` daemon over Protocol v2 (`internal/ipc/`).
- **Exact platform honesty:** Real OS and daemon limits (such as no ConPTY host on Windows yet, no `AF_UNIX` peer credentials on Windows, Apple Silicon-only `acmd-speech`, and GNOME Wayland windowing restrictions) are separated clearly from choices.

---

## 2. Technology Stack & Pinned Versions

### 2.1 UI Framework: `anomalyco/rune`

- **Repository & license:** `https://github.com/anomalyco/rune` (MIT).
- **Pinned revision:** `rev = "d1bc8097ac0fc9231a1e20c6ba032f9107046232"` across all Rune crates and companion patches.
- **Workspace crates used:**
  - `rune` (`default-features = false`; desktop target enables `accessibility`, `dbus`, `metal-backend`, `svg`, `x11`; omits `embedded-fonts` since the app bundles its own fonts).
  - `rune-core`, `rune-text`, `rune-kit` (`package = "rune-kit-core"`), `rune-fx`, `rune-mac` (macOS), `rune-notify`.
- **Synchronized `[patch.crates-io]` entries (all pinned to the same `rune` `rev`):**
  - `wgpu-hal` (DX12 adapter exposure, partial presents, removed-device fence handling)
  - `winit` (Windows taskbar init fix, Wayland `content_corner_radius`)
  - `sctk-adwaita` (rounded bottom corners on Wayland client-side frames)
  - `parley_engine` (Unicode Bidi L1 fix, cached segmenters and font metrics)
  - `naga` (WGSL constant-folding emit-range fix)
- **Pin lockstep check:** Add `scripts/check-rune-pins.sh` and run it in CI so every `rune*` dependency and `[patch.crates-io]` entry always shares the exact same commit hash.
- **Rendering backends:** Native Metal on macOS; `wgpu` DX12/Vulkan on Windows; `wgpu` Vulkan on Linux (Wayland and X11).
- **Headless verification:** Every Rune app runs headlessly (`--tree`, `--script`, `--snap`), allowing CI and agents to render views to PNG, inspect accessibility/element trees, and drive interactions without a display server.

### 2.2 Rust Toolchain & Cargo Profiles

- **`app-desktop/rust-toolchain.toml`:** `channel = "1.99.1"` with `components = ["clippy", "rustfmt"]`.
- **Workspace settings:** `edition = "2024"`, `resolver = "3"`.
- **Profiles:**
  - `[profile.dev.package."*"]`: `debug = false`, `opt-level = 2` (avoids a known `rustc 1.99.1` aarch64 miscompile at `opt-level = 1`), with `opt-level = 3` on frame-hot rendering crates (`rune`, `rune-paint`, `rune-text`, `rune-image`, `parley_engine`, `memchr`).
  - `[profile.dev-fast]`: inherits `dev`, `debug = 0`, `codegen-units = 64` for fast local iteration.
  - `[profile.release-thin]`: inherits `release`, `lto = "thin"`, `codegen-units = 16` for fast CI release verification.
  - `[profile.release]`: `lto = "fat"`, `codegen-units = 1`, `incremental = false` for shipped builds.
- **Workspace lints:** Deny `unsafe_op_in_unsafe_fn`, `unused_must_use`, `clippy::await_holding_lock`, `clippy::await_holding_refcell_ref`, `clippy::dbg_macro`; warn on `unsafe_code`, `clippy::unwrap_used`, `clippy::expect_used`, `clippy::undocumented_unsafe_blocks`.

### 2.3 Terminal Engine: `libghostty-vt` over Direct `HostSocket`

- **Pinned Ghostty release:** `v1.4.0` (commit `83fb95624b0439ee660c2679b43b38c8b63769cd`), built with **Zig `0.17.0`** — the same commit already pinned in [scripts/build-ghostty.sh](../scripts/build-ghostty.sh) for `internal/vt/`.
- **Cross-platform static builds:** Extend `scripts/build-ghostty.sh` and `.github/workflows/ghostty-archive.yml` to build and publish SHA-256-pinned `libghostty-vt` archives for:
  - `aarch64-macos` and `x86_64-macos` (`libghostty-vt.a`)
  - `x86_64-linux-gnu.2.31` and `aarch64-linux-gnu.2.31` (`libghostty-vt.a`, `-Dcpu=baseline`)
  - `x86_64-windows-msvc` and `aarch64-windows-msvc` (`ghostty-vt-static.lib`)
- **Offline/deterministic linking:** `acmd-vt/build.rs` links directly from `GHOSTTY_VT_LIB` (pointing to `build/ghostty/vt/...`) with zero network calls in CI or release builds, matching `scripts/ghostty-prebuilt.pin`.
- **Direct `HostSocket` attachment (no local PTY per pane):**
  - The macOS Swift app spawns `acmd host attach --session <id>` inside `GhosttyKit`'s PTY because `GhosttyKit` expects a child command.
  - In `app-desktop/`, each pane connects **directly** to the session's per-session `AF_UNIX` socket (`h-<last12>.sock`, see [internal/paths/paths.go](../internal/paths/paths.go)) and speaks [internal/term](../internal/term/term.go)'s wire protocol:
    - **Client → Host:** `[type: u8][length: u32 BE][payload]` (`'a'` attach with version `1`, rows/cols `u16 BE`, mode `"stream"`; `'i'` input; `'r'` resize; `'k'` kill).
    - **Host → Client:** raw VT byte stream (starting with the daemon's `libghostty-vt` state-restore snapshot, or 256 KiB replay fallback).
  - **Why this matters:**
    - Zero `acmd host attach` child processes per pane.
    - Works identically for local sessions and Remote sessions (the local daemon already exposes a local `h-<last12>.sock` relay for every Remote session).
    - Works on Windows today without a ConPTY host, because Windows 10 1803+ / 11 natively supports `AF_UNIX` sockets.
    - Leaves a clean hook to adopt `term.ModeRendered` later if the daemon adds it.
- **Rune GPU cell-grid renderer:** `acmd-vt` feeds bytes from `HostSocket` into `libghostty-vt`, tracks dirty rows/cursor state, and renders cells using Rune's GPU/text pipeline (`rune-text` + `rune-core`) with bundled **JetBrains Mono** variable font, Ghostty color palettes, cursor shapes, mouse/text selection, OSC 8 + regex file-path hyperlinks, and `ImePurpose::Terminal`.

---

## 3. Workspace & Crate Architecture (`app-desktop/`)

```mermaid
flowchart LR
    Daemon["acmd daemon (Go)"]
    Sock["daemon.sock (NDJSON v2)"]
    HostSock["h-*.sock (term binary stream)"]

    Daemon --- Sock
    Daemon --- HostSock

    subgraph Rust["app-desktop/ (Rust Workspace)"]
        Wire["acmd-wire (generated from catalog.schema.json)"]
        IPC["acmd-ipc (AF_UNIX pool, subscribe, SnapshotAssembler)"]
        VT["acmd-vt (libghostty-vt FFI, HostSocket, Rune grid)"]
        Core["acmd-core (headless models & state, >=80% cov)"]
        Platform["acmd-platform (tray, notify, popup, hotkeys, login)"]
        UI["acmd-ui (Rune binary, views, headless tests)"]
    end

    Sock <--> IPC
    HostSock <--> VT
    Wire --> IPC
    Wire --> Core
    IPC --> Core
    Core --> UI
    VT --> UI
    Platform --> UI
```

### 3.1 Crates in `app-desktop/`

| Crate | Path | Responsibility | GUI / OS Deps |
|---|---|---|---|
| `acmd-wire` | `app-desktop/crates/acmd-wire` | Generated Rust `serde` types, `Op` table, `MUTATIONS`, and `PROTO = 2` (`src/wire_gen.rs`). Verified against all 11 golden JSON fixtures in `internal/ipc/testdata/wire/*.json`. | Pure Rust |
| `acmd-ipc` | `app-desktop/crates/acmd-ipc` | Cross-platform `AF_UNIX` transport (Unix `std::os::unix::net`; Windows WinSock `AF_UNIX` via `windows-sys` / `uds_windows`), pooled RPC connections (up to 4 idle, 30s timeout; untimed `speech.say`), dedicated `subscribe(since)` stream with reconnect/backoff, `SnapshotAssembler` (including `others` for forward-compatible unknown entity types), daemon auto-start, `ClientIdentity` (`kind: "desktop"` or OS-specific `"mac"`/`"windows"`/`"linux"`), `PresenceReporter`. | Minimal OS socket FFI |
| `acmd-vt` | `app-desktop/crates/acmd-vt` | `libghostty-vt` C FFI (`build.rs` + safe wrapper), `HostSocket` async/threaded I/O loop using `polling`, Ghostty theme file parser (`~/.config/ghostty/themes` + bundled themes), key/mouse/IME encoding, selection & clipboard, link/file-path resolver, Rune terminal surface widget. | `libghostty-vt`, `rune-core`, `rune-text` |
| `acmd-core` | `app-desktop/crates/acmd-core` | Pure headless state & logic (mirrors all Swift models, tested with >=80% coverage): `SessionStore`, `SidebarLayout`, `SidebarStrip`, `PaneTree`, `PaneSets` (+ Side-by-Side), `Keymap` (50+ actions, clash detection, `keys.set`), `Mute`, `Palette`, `InboxModel`, `ScheduledModel` + `ScheduleBuilder`, `ChangesModel` + `DiffText`, `TranscriptModel`, `FanOutDraft`, `HarnessList`, `RemoteSettingsModel`, `KnownHosts`, `RemoteBrowserModel`, `RemoteFolderChooser`, `SettingsModel` (optimistic conflict resolution), `ReleaseNotes`, `SpeechController`, `Health`, `AppTheme`, local UI prefs (`desktop-ui.json`). | Pure Rust |
| `acmd-platform` | `app-desktop/crates/acmd-platform` | OS trait implementations: native menu bar (`App::menu`), system tray (`App::tray`), OS notifications (`rune-notify` + actionable pairing alerts), Dock/taskbar unread badge, floating Reply Popup (`window` + `overlay` styles), global hotkeys, system idle time, Open at Login, native folder/file/color pickers, open URL/file/reveal in file manager, single-instance forwarding, package-manager `acmd` upgrade helper, log file rotation (`app.log`). | OS APIs + Rune platform hooks |
| `acmd-ui` | `app-desktop/crates/acmd-ui` | Binary (`agent-command-ui` / `Agent Command`): Rune app entry point, main 3-column window, multi-window Settings & Transcripts, Reply Popup window, overlays/modals, Markdown renderer & syntax-highlighted Markdown editor, Diff viewer, pixel agent marks, and Rune headless verification test suite. | `rune`, `rune-kit`, `rune-fx` |

### 3.2 Wire Type Code Generation

Following the pattern in [app-web/scripts/gen-wire.mjs](../app-web/scripts/gen-wire.mjs):
- Add a generator (`scripts/gen-rust-wire` in Go or Rust) reading [internal/catalog/testdata/catalog.schema.json](../internal/catalog/testdata/catalog.schema.json) and emitting `app-desktop/crates/acmd-wire/src/wire_gen.rs`.
- `make test-desktop` runs `--check` so CI fails immediately if a Go wire/catalog change did not regenerate `wire_gen.rs`.
- `acmd-wire` unit tests deserialize every file in `internal/ipc/testdata/wire/*.json` (`snapshot.json`, `session.json`, `results.json`, `inbox.json`, `screen.json`, `transcript.json`, `diff.json`, `diff_file.json`, `fanout.json`, `error.json`, `hello.json`), matching Swift's `WireFixtureTests.swift`.

### 3.3 Client Identity & Local Preferences

- **Client identity:** Persisted UUID `client_id` + device name sent in `ClientHello` (`caps: ["notify", "sound", "attach", "speech"]` where supported, `on_host: true`).
- **Daemon-owned settings:** All host/device settings go through `config.get` / `config.set` (and `keys.set`, `layout` / `layout.set`, `client.profile`, `client.presence`).
- **App-local preferences:** Stored in `<ConfigDir>/desktop-ui.json` (sidebar width, collapsed strip state, view mode/sort/filter, workspace collapse state, mute list, popup enabled/style/autoplay, changes panel width & file-list height, last seen release-notes version, window geometry). Theme and terminal font also stay compatible with `<ConfigDir>/ghostty.conf`.

---

## 4. Complete Feature Parity Matrix (vs macOS `app/`)

Every feature in `app/` and [features.md](features.md) is required before cutover.

### 4.1 Windowing, Layout, Panes & Sets

- Single-instance enforcement with `--new-instance` and `--session <id>` launch flags.
- Closing the main window hides it to background (keeping tray, Reply Popup, notifications, and badge alive); explicit Quit exits.
- 3-column resizable split layout:
  1. **Left — Sidebar** (`200–360 pt`, persisted width) collapsible to a **48 pt status-count icon strip** (`waiting ?`, `error !`, `busy ▸`, `starting …`, `done ✓`, `paused ‖`, `finished ■`, `unknown –`, plus plain terminals; clicking cycles matching sessions).
  2. **Center — Pane Area** (`PaneTree` recursive binary splits to any depth, draggable dividers with 0.1 min ratio, directional focus, equalize, close pane without ending session).
  3. **Right — Changes Panel** (collapsible, min `260 pt`, persisted width).
- **Daemon-synced Session Sets:** Splits create sets; sidebar and Inbox draw tree connectors; selecting a member restores the full split tree; Move Out of Set detaches a session; layout syncs per `client_id` via `layout` / `layout.set` (300ms debounce).
- **Side by Side (`⌃⌘B` / platform equivalent):** Temporary equal-column comparison view for 2+ marked sessions or a fan-out group (auto-opens on new fan-out); returns to prior layout when leaving.
- **Pane Header:** Animated pixel agent mark (Claude crab, Antigravity arch, `$` terminal, generic `●`), display name, status + detail, harness name, description, clickable short `acmd` and agent (`claude`/`agy`) ID tags (hover for full ID, click to copy), and `cwd`. Unfocused panes in multi-pane splits dim by 25%.
- **Empty / Stopped / Disconnected Pane Prompts:** Click to resume a stopped session or reconnect a disconnected Remote host.
- **Bottom Status Bar:** Warnings popover button, live session summary (`"1 needs you · 2 busy"`), focused session status line, speech download progress bar, `acmd` upgrade spinner, Read Aloud toggle, popup/speech bell menu, Inbox columns/stacked toggle, `Scheduled` button (with red failing badge), `Inbox` button (with unread count), update-available indicator, and app version.

### 4.2 Sidebar, Workspaces, Groups, Folders & Archive

- **Workspaces:** Workspace picker (`All workspaces` or single local/remote workspace), collapsible headers with description/count/urgent badge, keyboard cycling, Create/Edit/Archive/Unarchive/Reorder (`WorkspaceForm`), quick links menu, cascading default folder and worktree setup command.
- **Groups, Folders, Schedule Groups & Fan-out Groups:** 2-level nesting, 3-tier color picker (12 theme ANSI colors, 12 fixed dark/light adaptive colors, custom `#RRGGBB` color picker), Focus mode (collapses other groups, restores previous collapse state), convert Group ↔ Folder, Change Path, Worktree Setup Command, drag-and-drop reordering and moving sessions/groups across groups/workspaces/No group, archive/delete with confirmation.
- **Child Sessions & Sub-agents:** Sessions started inside another session nest up to 4 levels deep with disclosure arrows; Claude sub-agents list under their session (`"3 sub-agents · 1 running"`) and open dedicated Transcript windows on click.
- **Views, Sorting & Filtering:** `Groups` vs flat `List`; sort by Created, Name, Activity, Status, or Folder (asc/desc); host filter (`All`, `Local`, `Remote`, or specific host).
- **Keyboard-first Sidebar:** Toggle focus, `↑/↓/j/k/⌃J/⌃K` cursor, `←/→` collapse/expand, `x` multi-mark, `↩` open, `1–9` jump, `⇥` next needing attention, `esc` return to terminal.
- **Archived Section:** Collapsible at bottom, grouped by workspace/group, context actions for View Transcript, Copy Transcript Path, Unarchive, Unarchive Into (existing or new workspace, with name-clash dialog), Delete/Purge (with worktree removal notice), and Clear Archive.

### 4.3 Terminal Emulation, Appearance & Links

- **`libghostty-vt` terminal pane:** Live VT state, full scrollback, alternate screen, reflow on resize, occlusion culling when off-screen so hidden sessions keep their socket attached without burning GPU frames.
- **Fonts & Themes:** Bundled JetBrains Mono variable font; monospaced family picker + font size (`8–32 pt`); Ghostty theme library (bundled + user `~/.config/ghostty/themes`); searchable live-preview Theme Picker (50ms debounce) updating both terminals and UI chrome (`AppTheme` derived from theme `background`, `foreground`, and 16-color ANSI palette).
- **Keyboard, IME & Mouse:** Full keyboard & modifier handling (including `option-as-alt` on macOS and Kitty keyboard protocol via `libghostty-vt`), IME composition (`ImePurpose::Terminal`), mouse button/drag/wheel reporting with smooth trackpad scroll, cursor switching (`iBeam` ↔ `pointingHand` over links).
- **Hyperlinks & File Links:** `⌘`-click (macOS) / `Ctrl`-click (Windows & Linux) on web/mail URLs opens the default browser; file paths (`/abs`, `./rel`, `../rel`, `~/`, `src/foo.rs:42:10`, `file://`) resolve against session `cwd` and open via daemon `editor.open` (never executed).
- **Clipboard & Screen Actions:** Copy, Paste, Select All, Clear Screen, Scroll to Top/Bottom, Font Size +/-/Reset. Programmatic OSC 52 clipboard reads requiring confirmation remain refused until a permission prompt is designed (matching `app/`).

### 4.4 Sessions, Harnesses, Fan-out, Resume, Take Over & Worktrees

- **Quick Create & Picker:** Instant default session in current context, new plain terminal, and full Harness Picker (machine selector via `⇥`, group/folder picker, **In a new worktree** toggle + optional `acmd/<branch>` name, searchable numbered harness list, local native folder picker or Remote Folder Chooser, Mute checkbox).
- **Harnesses:** Multiple named Claude (`CLAUDE_CONFIG_DIR`) and Antigravity profiles, generic fallback for unknown daemon kinds, daemon-described per-kind settings (switches, choices, lists, text), extra CLI args validation, default harness selection.
- **Fan-out:** New Fan-out form (Markdown prompt, name, folder, per-harness rows with editable settings & saveable fan-out defaults, git worktree location chooser with saveable default), Fan Out to Another Harness, Show Prompt, Fan Out N Marked Sessions, auto-open Side by Side, leave-fan-out confirmation.
- **Resume:** Cross-host resumable session browser (`All`/`Local`/`Remote`/host via `⇥`), search by name/ID/folder, git branch & activity time, live-agent warning confirmation, raw session/conversation UUID lookup.
- **Take Over:** Start a new session (or target an existing session on the same host) to take over from any session with a transcript.
- **Rename & Archive:** Single and multi-session rename with auto-numbering preview (`name - 1`, `name - 2`); contextual archive/delete confirmations.
- **Command Palette:** Full context-aware searchable palette + session quick switcher covering every action across sessions, groups, workspaces, panes, screen, Inbox, Scheduled, Speech, Remote, Popup, Themes, Shortcuts, Release Notes, Report, Settings, and Quit.

### 4.5 Attention: Inbox, Reply Popup, Notifications, Mute, Read Aloud & Hotkeys

- **Full-window Inbox:** Resizable 3-pane Columns or Stacked layout (`Queue`, `All`, Sets, Agent sessions), paginated message list, Markdown reader, numbered `1–9` option buttons for questions/permissions, multiline reply box with per-session persisted drafts, multi-mark (`x`), dismiss (`d`), toggle read/unread (`u`), jump to session (`g`), Read Aloud, follow-replacement.
- **Floating Reply Popup:** Two styles (`window` that drops behind on outside click; `overlay` always-on-top over a 50% dimmed screen), auto-opens per `PopupOpens` (`needsYou` / `everything` / `never`, synced via `client.profile`), non-activating on open until clicked or focused via global hotkey, optional auto-read-aloud, suppresses duplicate OS banners when active.
- **OS Notifications & Mute:** Routed by `client_id`, click focuses session, withdrawal support, actionable Remote pairing notifications (`Approve` / `Show in Settings`), per-app session/group mute (inherited by child groups/sessions, crossed-out bell icon).
- **Read Aloud:** Driven via daemon (`speech.say`, `speech.stop`, `speech.install`, `Snapshot.speech`), gated on `Snapshot.speech.supported`; download progress bar, voice picker, speed slider (`0.5×–2.0×`), Play a Sample, Inbox/Popup speaker button & shortcut.
- **Tray / Menu Bar & Dock / Taskbar:** Optional system tray/menu bar icon with dynamic menu (Open, Inbox with waiting count, Scheduled, New Default Session, New Session, Reply Popup toggle, Settings, Shortcuts, Quit); unread badge on Dock/taskbar icon.
- **Global Hotkeys & Presence:** Two customizable system-wide hotkeys (open/focus Reply Popup; bring app forward / hide); presence reporter (`active` / `idle` after 180s / `background` + focused session ID every 30s and on focus change).

### 4.6 Scheduled Jobs & Markdown

- **Scheduled Jobs:** Full CRUD overlay: visual schedule builder (`minutes`, `hours`, `daily`, `weekdays`, `weekly`, `monthly`, `once`, `custom` cron) with live daemon validation (`job.check`) and next-3-runs preview, inline Markdown prompt OR external Markdown prompt file (`job.prompt.read`/`write`), workspace/group/folder assignment, folder vs new git worktree, per-harness setting overrides, auto-archive, run-missed, Wake toggle (macOS), Run Now, Pause/Resume, Duplicate, Delete, optimistic concurrency conflict resolution, run history with clickable session links.
- **Markdown Renderer & Editor:** Full GFM rendering (headings, nested lists, blockquotes, fenced code blocks, tables, horizontal rules, inline code/links/styles) used in Inbox, Reply Popup, Transcripts, Fan-out Prompt, Scheduled Jobs, and Preview. Syntax-highlighted Markdown editor with toolbar, formatting shortcuts, list/checklist/quote continuation, undo, and Write/Preview toggle.

### 4.7 Changes Panel & Multi-Window Transcripts

- **Changes Panel:** Follows focused session (local or Remote via `session.diff`), polls every 2s only while open and window is visible; `Uncommitted` vs `Branch` toggle with branch summary; resizable file list (`A`/`M`/`D`/`R`/`!`/`?`, `+`/`-` stats, binary/truncated indicators, keyboard nav); diff viewer with separate gutter (old/new line numbers + sign) so copying yields clean code without gutter characters; scroll preservation across refreshes; **Explain File**, **Explain This Block**, and **Explain Selected Lines** (`session.explain`).
- **Transcripts:** Separate windows per session or sub-agent (`session.transcript`, 1.5s live poll, scroll-up pagination, sticky tail + `Jump to the end`), conversational turns with collapsible tool-call summaries (count, failures, duration), expandable tool input/output folded at 40 lines with `Show all N lines`, timestamps with hover full date, and `Open sub-agent` links.

### 4.8 Remote Sessions, Tailscale, Settings & Upkeep

- **Remote & Tailscale:** Hosting on/off, live status/port/fallback display, listen interface, default Remote flag, mTLS host/client `SHA256:` fingerprints + custom PEM cert/key files + regenerate identity, Pending requests (with badge + notifications, Approve/Deny), Authorized clients (add by fingerprint or cert, rename, scope `read`/`act`/`admin`, disconnect, revoke), live Connected clients (5s refresh), Tailscale toggle/sign-in/expiry/peer discovery/1-click Add/Sign Out, Known Hosts CRUD + connect/disconnect + rich connection state & retry countdown, full-window Remote Hosts Browser, Remote Folder Chooser (`..`, hidden files, mkdir, recent folders), Remote host Settings picker, Agent Remote Control toggle.
- **Settings Window (all 12 sections):** General, Harnesses, Notifications (local & per-Remote-host), Reply Popup, Read Aloud, Scheduled Jobs, Remote, Appearance, Keyboard, Editor, Web UI, Advanced (`doctor`, `init`, open/reveal config files) — with optimistic conflict banners (`Use Mine`) and `config.toml` syntax error banner.
- **Keyboard Shortcuts Editor:** All 50+ remappable actions across 8 sections, layout-independent key recorder, validation & clash detection, per-action & global reset, synced via `keys.set`.
- **Onboarding, Updates, Release Notes & Diagnostics:** First-launch `setup.offer` / `setup.refresh` handling, status-bar update indicator, automatic `acmd` package-manager upgrade on `acmd.older_than_app`, bundled `release-notes.json` auto-popup after updates (with breaking-change callouts and PR links), Bug Report / Feature Request modal (`report.details` / `report.page` with sanitized daemon log preview), and rotating `app.log` diagnostics.

---

## 5. Exact Platform Limits & Cross-OS Behavior Matrix

Real OS and daemon limits are marked **Limit**; intentional platform conventions are marked **Choice**.

| Area | macOS | Windows | Linux (X11) | Linux (Wayland) | Type |
|---|---|---|---|---|---|
| **Local IPC & HostSocket** | `AF_UNIX` in `$TMPDIR/agent-command-$UID`, verified via `LOCAL_PEERCRED` | `AF_UNIX` in `%LOCALAPPDATA%\agent-command\run`, secured by protected user-only DACL (no `AF_UNIX` peer creds on Windows) | `AF_UNIX` in `$XDG_RUNTIME_DIR/agent-command`, verified via `SO_PEERCRED` | Same as X11 | Limit (Windows peer creds) |
| **Local Session Hosting** | Full (`acmd` daemon + PTY host + `libghostty-vt`) | Client-only daemon today (**no ConPTY host yet**); connects to Remote hosts | Full (`acmd` daemon + PTY host + `libghostty-vt`) | Full | Limit (daemon; Follow-up 1) |
| **Read Aloud (`acmd-speech`)** | Supported on Apple Silicon (MLX/Metal via daemon) | Unavailable today; gated on `Snapshot.speech.supported` | Unavailable today; gated on `Snapshot.speech.supported` | Unavailable today; gated on `Snapshot.speech.supported` | Limit (helper; Follow-up 2) |
| **Scheduled Wake** | Supported (`pmset` + sudoers via daemon) | Hidden (gated on `Snapshot.wake`) | Hidden (gated on `Snapshot.wake`) | Hidden (gated on `Snapshot.wake`) | Limit (macOS daemon feature) |
| **Reply Popup (`window` & `overlay`)** | Native non-activating `NSPanel` + dimmed fullscreen overlay | Native `WS_EX_NOACTIVATE` + `WS_EX_TOPMOST` window & dimmed overlay | EWMH `always-on-top` window + dimmed overlay | KDE/Sway/Hyprland: `zwlr_layer_shell_v1`; **GNOME Wayland:** normal window + notification actions (compositor blocks global placement/focus) | Limit (GNOME Wayland) |
| **Global Hotkeys** | Carbon `RegisterEventHotKey` (no Accessibility permission needed) | Win32 `RegisterHotKey` | X11 `XGrabKey` | `xdg-desktop-portal` `GlobalShortcuts` (user-configured in compositor settings) | Limit (Wayland portal model) |
| **Default Shortcut Modifiers** | `⌘` / `⇧⌘` / `⌥⌘` / `⌃⌘` (preserves `Ctrl+C` etc. in terminals) | `Ctrl+Shift` / `Alt` (avoids colliding with terminal `Ctrl+key` sequences) | `Ctrl+Shift` / `Alt` | `Ctrl+Shift` / `Alt` | Choice (terminal ergonomics) |
| **System Tray / Menu Bar** | `NSStatusItem` (`App::tray`) + native top menu bar (`App::menu`) | Windows Notification Area icon (`App::tray`) + window menu bar | `StatusNotifierItem` via D-Bus (`App::tray`) + window menu bar | `StatusNotifierItem` via D-Bus (needs AppIndicator extension on GNOME) | Limit (GNOME tray extension) |
| **Unread App Badge** | Dock tile + `UNUserNotificationCenter` badge | Taskbar overlay icon (`ITaskbarList3::SetOverlayIcon`) | Launcher/Unity D-Bus `Update` count (where DE supports it) | Same as X11 | Limit (DE-dependent on Linux) |
| **Open at Login** | `SMAppService` | Per-user Registry `Run` / Startup shortcut (alongside `acmd` logon task) | `~/.config/autostart/agent-command.desktop` | Same as X11 | Choice (OS convention) |
| **Native Pickers & Openers** | `NSOpenPanel`, `NSColorPanel`, `NSWorkspace` | Win32 `IFileDialog`, color picker, `ShellExecuteW` | `xdg-desktop-portal` / native dialog, `xdg-open` | `xdg-desktop-portal` with `xdg-foreign` parent modality, `xdg-open` | Choice (OS convention) |

---

## 6. Unified Installer, Daemon Lifecycle & Packaging

Installing Agent Command must install and wire up **both** the Go daemon (`acmd`) and the desktop UI when requested, while letting users pick the exact footprint they need from one installer.

### 6.1 Three Install Modes

| Mode | What gets installed | Daemon behavior | Typical use |
|---|---|---|---|
| **Headless** (`--mode headless`) | `acmd` CLI + daemon + service (`launchd` / `systemd` / Task Scheduler) + hooks + TUI + embedded Web UI. No desktop UI binary. | Full local host daemon on macOS/Linux. *(On Windows, runs as CLI/Web-UI relay until Follow-up 1 adds ConPTY.)* | Remote Linux/macOS servers, containers, SSH machines |
| **Client only** (`--mode client`) | Desktop UI + `acmd` binary configured in `client_only` mode + OS app entry (`.app`, Start Menu shortcut, `.desktop`). | Daemon runs at login in `client_only` mode: connects to Remote hosts over mTLS/Tailscale, installs no agent hooks, runs no local sessions or schedules. | Laptops or Windows workstations connecting exclusively to Remote hosts |
| **Both** (`--mode both`, default on desktop) | Full `acmd` (CLI, daemon, service, hooks, speech helper on macOS) + Desktop UI + OS app entry + Ghostty themes. | Full local host daemon + Remote sessions. | Daily-driver macOS/Linux/Windows desktops |

**Required small Go daemon addition:** Today [internal/cli/clientonly.go](../internal/cli/clientonly.go) sets `clientOnly = runtime.GOOS == "windows"`. Add an explicit `daemon.client_only = true` setting in `config.toml` (and `acmd init --client-only`) so macOS and Linux machines installed in **Client only** mode reuse the exact same `daemon.Config.ClientOnly` code path without installing Claude/Antigravity hooks or starting a local host listener.

### 6.2 Unified Installer (`scripts/install.sh` & `scripts/install.ps1`)

Upgrade the existing zero-dependency installers served from `main`:
- **macOS & Linux:** `curl -fsSL https://.../install.sh | sh`
- **Windows:** `irm https://.../install.ps1 | iex`

Behavior:
1. When stdin is a TTY and `--mode` is omitted, prompt interactively:
   - `1) Both — local daemon + desktop app (recommended)`
   - `2) Client only — desktop app connecting to Remote hosts`
   - `3) Headless — daemon and CLI only (no desktop app)`
2. Non-interactive / automated usage accepts `--mode headless|client|both` (defaulting to `headless` over SSH or when no graphical display is detected, and `both` otherwise).
3. Downloads the matching archives from the latest tap release, verifies SHA-256 against `checksums.txt` (and `gh attestation verify` when `gh` is signed in).
4. Installs binaries, themes, and desktop integration (`.app` with quarantine cleared on macOS; Start Menu shortcut on Windows; `.desktop` + icon on Linux), then runs `acmd init` (or `acmd init --client-only`).
5. Tested in `test/install` against a fake tap release for all three modes.

### 6.3 Package-Manager Channels (Backed by the Same Release Archives)

Package managers stay first-class for users who prefer them and map cleanly onto the same headless vs desktop split:
- **macOS (Homebrew):**
  - `brew install brettmostert/tap/acmd` → Headless.
  - `brew install --cask brettmostert/tap/agent-command` → Both (Cask declares `depends_on formula: "brettmostert/tap/acmd"`, self-signed initially as today; drops the macOS 26 Tahoe-only requirement once Swift `app/` is retired and replaced by Rune).
- **Windows (Scoop + zip):**
  - `scoop install acmd` → Headless/CLI relay (`acmd.exe` + `acmdw.exe` + logon task).
  - `scoop install agent-command` → Desktop UI manifest declaring `"depends": "brettmostert/acmd"`, adding a Start Menu shortcut for the UI.
  - Standalone `AgentCommand-windows-{amd64,arm64}.zip` bundles UI + `acmd.exe` + `acmdw.exe` + themes for the unified `install.ps1`.
- **Linux (`.deb`, Arch `PKGBUILD`, tarball/AppImage):**
  - `.deb` (via `nfpm`) and Arch `PKGBUILD` split packages: `acmd` (static Go binary, systemd user unit) and `agent-command` (desktop UI, `.desktop`, icon, themes, `Depends: acmd (= <version>)`).
  - Tarball / AppImage bundles `acmd` and `agent-command-ui` side by side.
  - Flatpak and Snap remain out of scope because sandboxing blocks PTY hosts, agent hooks, and host editors.

### 6.4 Runtime Daemon Discovery, Auto-Start & Version Sync

- **Locating `acmd`:** `acmd-ipc` checks `$ACMD_BIN`, then a sibling `acmd` / `acmd.exe` next to the UI binary, then package-manager paths (`/opt/homebrew/bin/acmd`, Scoop shim), then `PATH`.
- **Auto-start:** If `daemon.sock` is unreachable at launch, the UI spawns `acmd daemon` detached (`acmdw.exe` on Windows so no console window flashes). First run triggers `acmd`'s built-in setup.
- **CLI launcher ([internal/cli/ui.go](../internal/cli/ui.go)):** Update `chooseUI` and `localUIEnv` so a bare `acmd` detects and launches the desktop UI on macOS, Linux (when `WAYLAND_DISPLAY` or `DISPLAY` is set and not over SSH), and Windows (when `agent-command-ui.exe` is installed).
- **Version skew (`acmd.older_than_app`):** When daemon health reports an older `acmd`, the UI upgrades it automatically when package-manager-managed (`brew upgrade brettmostert/tap/acmd` on macOS; `scoop update acmd` on Windows) or prompts with the exact upgrade command when installed manually.

---

## 7. Phased Delivery Roadmap

During Phases 1–6, `app/`, `internal/linuxui/`, and `app-linux/` remain untouched and shipping.

### Phase 1: Workspace Foundation, `libghostty-vt` Windows Build, Wire Codegen & IPC
- Scaffold `app-desktop/` Cargo workspace (`rust-toolchain.toml` at `1.99.1`, `edition = "2024"`, `resolver = "3"`, pinned `anomalyco/rune` `rev = "d1bc8097ac0fc9231a1e20c6ba032f9107046232"` + synchronized `[patch.crates-io]`, workspace lints, build profiles).
- Add `scripts/check-rune-pins.sh`.
- Extend `scripts/build-ghostty.sh` and `.github/workflows/ghostty-archive.yml` to build and archive `libghostty-vt` for Windows MSVC (`x86_64` and `aarch64`) and Linux alongside macOS.
- Implement `scripts/gen-rust-wire` → `acmd-wire/src/wire_gen.rs` + wire fixture tests against `internal/ipc/testdata/wire/*.json`.
- Implement `acmd-ipc`: cross-platform `AF_UNIX` transport (Unix + Windows), pooled RPC calls, `subscribe(since)` stream, `SnapshotAssembler`, `ClientIdentity`, `PresenceReporter`, daemon auto-start.
- Add `daemon.client_only` config option and `acmd init --client-only` in Go for macOS/Linux Client-only installs.
- **Exit gate:** `cargo test` passes on macOS, Linux, and Windows; `acmd-ipc` connects to a live `acmd` daemon and receives snapshots on all three OSes; `libghostty-vt` links cleanly on all three OSes.

### Phase 2: Terminal Engine (`acmd-vt`) & Core Desktop Shell
- Build `acmd-vt`: safe `libghostty-vt` FFI wrapper, direct `HostSocket` 5-byte binary attach loop, dirty-row Rune GPU grid renderer, bundled JetBrains Mono font, Ghostty theme parser & live Theme Picker, mouse/keyboard/IME (`ImePurpose::Terminal`), selection/clipboard, OSC 8 + file-path click-to-open, screen actions.
- Build core `acmd-core` models and `acmd-ui` shell:
  - Main 3-column window, native menus, single-instance handling, hide-on-close.
  - Full Sidebar: Workspaces, 2-level Groups/Folders/Schedule/Fan-out groups, 3-tier colors, Focus mode, DnD, child sessions, sub-agents, sorting/filtering, keyboard nav, collapsed 48 pt status strip, Archived section.
  - Pane area: recursive `PaneTree` splits, draggable dividers, daemon-synced `PaneSets`, Side-by-Side view, Pane Headers with animated pixel marks & clickable ID tags, stopped/disconnected prompts.
  - Bottom Status Bar, customizable `Keymap` (`keys.set`), and full Command Palette / quick switcher.
- **Exit gate:** Can run, split, organize, theme, and interact with local (macOS/Linux) and Remote (all 3 OSes) agent sessions smoothly at 60–120 Hz.

### Phase 3: Attention, Reply Popup & OS Integrations
- Implement `acmd-platform` across macOS, Windows, and Linux (X11 + Wayland):
  - System tray / menu bar icon with dynamic menu.
  - OS notifications (`rune-notify`) with click-to-focus, withdrawals, and actionable Remote pairing alerts.
  - Dock / taskbar unread badge.
  - Floating Reply Popup (`window` and dimmed `overlay` styles, plus GNOME Wayland fallback) and global hotkeys.
  - Idle time detection, Open at Login, native file/folder/color pickers, URL/file opener.
- Build Full-Window Inbox (Columns & Stacked layouts, Markdown reader, numbered answers, reply drafts, multi-mark/dismiss/read toggles) and Reply Popup view.
- Implement per-app Mute and daemon-backed Read Aloud (`SpeechController`, gated on `Snapshot.speech.supported`).
- **Exit gate:** Background operation, notifications, tray, badge, Reply Popup, global hotkeys, Inbox, and macOS Read Aloud match `app/`.

### Phase 4: Agent Workflows, Changes, Transcripts & Scheduled Jobs
- Harness Picker (machine/group/worktree/harness/folder selection) and Remote Folder Chooser.
- Fan-out workflows (New Fan-out, Fan Out to Another Harness, Show Prompt, Fan Out N Marked Sessions).
- Resume browser (cross-host, live-agent warning, raw UUID lookup), Take Over, batch Rename, Archive/Purge/Clear Archive confirmations.
- Shared Markdown renderer (`rune-kit` + GFM blocks/tables) and syntax-highlighted Markdown editor (toolbar, shortcuts, list continuation, preview).
- Changes Panel (`Uncommitted`/`Branch`, 2s visibility-gated poll, gutterless copy, Explain File/Block/Selected Lines).
- Multi-window Transcripts (1.5s poll, scroll-up pagination, turns, collapsible tool summaries, 40-line folding, sub-agent window links).
- Scheduled Jobs overlay (visual schedule builder, live cron validation, inline & file-backed prompts, run history, macOS Wake controls).
- **Exit gate:** Every daily agent workflow works end-to-end on local and Remote sessions.

### Phase 5: Remote, Tailscale, Settings & Upkeep
- Remote Settings (Hosting, Identity/Certs, Pending Requests, Authorized & Connected Clients, Tailscale, Known Hosts) and full-window Remote Hosts Browser.
- All 12 Settings sections in a dedicated Settings window (with optimistic conflict handling and Remote host settings picker).
- Keyboard Shortcuts editor (all 50+ actions, recorder, clash detection, `keys.set` sync).
- First-launch onboarding (`setup.offer` / `setup.refresh`), Release Notes auto-popup (from build-time `release-notes.json`), Bug Report / Feature Request modal, `app.log` rotation, `acmd` version-skew auto-upgrade, and `internal/cli/ui.go` launcher updates.
- **Exit gate:** Complete feature parity checklist against `app/` is 100% green.

### Phase 6: Testing, Unified Installer, CI & Packaging
- Enforce >=80% coverage across `acmd-core`, `acmd-wire`, and `acmd-ipc`.
- Build Rune headless UI verification suite (`--tree`, `--script`, `--snap`) covering sidebar, panes, Inbox, Reply Popup, Changes, Transcripts, Settings, and terminal rendering.
- Wire `Makefile` targets (`lint-desktop`, `test-desktop`, `vuln-desktop`, `desktop`) and `.github/workflows/ci.yml` jobs on `macos-26`, `ubuntu-latest`, and `windows-latest`.
- Upgrade `scripts/install.sh` and `scripts/install.ps1` with interactive + `--mode headless|client|both` selection and tests in `test/install`.
- Add release packaging in `.github/workflows/release.yml` for macOS (`.app` zip + Homebrew Cask), Windows (zip + Scoop `agent-command` manifest), and Linux (`.deb`, Arch `PKGBUILD`, tarball/AppImage).
- **Exit gate:** Clean CI and release dry-run across macOS, Windows, and Linux; all three installer modes verified.

### Phase 7: Stabilization, Cutover & Cleanup
- Dogfood `app-desktop/` on macOS, Windows, and Linux against real daily workloads (local + Remote sessions, upgrades, sleep/wake, high-output agents).
- Switch Homebrew Cask (`packaging/homebrew/agent-command.rb.tmpl`) and release pipeline from Swift `app/` to `app-desktop/`.
- Retire `app/`, `internal/linuxui/`, `cmd/agent-command-ui/`, and `app-linux/`.
- Update `AGENTS.md`, `CONTRIBUTING.md`, `Makefile`, `README.md`, and [features.md](features.md) to reflect the single desktop UI.

---

## 8. Testing, Quality Gates & CI

| Gate | Command | What it enforces |
|---|---|---|
| Formatting & lint | `make lint-desktop` | `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `scripts/check-rune-pins.sh` |
| Wire sync & fixtures | `make test-desktop` | `wire_gen.rs --check` against `catalog.schema.json`; decode all `internal/ipc/testdata/wire/*.json` |
| Unit coverage | `make test-desktop` | `cargo llvm-cov` >=80% line coverage across `acmd-core`, `acmd-wire`, `acmd-ipc` |
| Headless UI suite | `make test-desktop-ui` | Rune headless `--script` / `--tree` / `--snap` behavioral tests (runs on `ubuntu-latest` without a display) |
| Vulnerability & license scan | `make vuln-desktop` | `cargo audit` + `cargo deny` (blocks GPL regressions such as `espeak`) |
| Cross-OS builds | CI matrix (`macos-26`, `ubuntu-latest`, `windows-latest`) | Full compile + link against pinned `libghostty-vt` on all three OSes |

---

## 9. Tracked Follow-Up Plans (Out of Scope Here)

Both items below are independent daemon/helper projects. Because `app-desktop/` gates local-host ops on `Hello.Ops` and Read Aloud on `Snapshot.speech.supported`, **neither requires UI rework** once implemented:

1. **Follow-up 1 — Local Sessions on Windows (ConPTY Host):**
   - Add a ConPTY PTY host to `internal/term/` on Windows.
   - Link Windows `libghostty-vt` (already built for `app-desktop/` in Phase 1) into `acmd.exe` so Windows hosts keep exact screen state.
   - Add Windows login environment capture, foreground process detection, Claude/Antigravity hooks, worktree commands, and `editor.open`.
   - Flip Windows `acmd.exe` from forced `ClientOnly` to supporting all three installer modes (`headless`, `client`, `both`) with local sessions.

2. **Follow-up 2 — Cross-Platform Read Aloud (`acmd-speech` on Windows & Linux):**
   - Implement a compatible Unix-socket TTS helper (`speak`, `stop`, `ping`, `status`, `stream`, `synth`) for Windows and Linux backed by ONNX Runtime / Kokoro-82M (avoiding GPL `espeak`, matching the existing check in `Makefile`).
   - Wire helper packaging into Windows and Linux releases and enable `Snapshot.speech.supported` in `internal/speech/` once available.
