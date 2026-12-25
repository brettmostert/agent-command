# Agent Command

> [!WARNING]
> **Very early development: not even beta yet.** Expect rough edges, missing pieces and breaking changes between releases, with no upgrade path kept for old versions. Don't rely on it for anything important yet.

Run Claude Code and Antigravity sessions, and terminals, side by side, in a native cross-platform desktop app (macOS, Linux and Windows) built on [Rune](https://github.com/anomalyco/rune) and [libghostty-vt](https://github.com/ghostty-org/ghostty), or in your browser. Sessions run in a daemon, so they keep running when you close a pane or quit the app. Each one shows its live status: busy, waiting on you, done, paused or error.

![Agent Command: groups and folders in the sidebar, a Claude session and a terminal split side by side](docs/images/demo.png)

## Features

[docs/features.md](docs/features.md) has the detail: every key, setting and option.

**Sessions**

- **Sessions that last:** closing a pane or quitting the app only detaches. Archiving ends a session, and agents can be unarchived and resumed.
- **The archive clears itself:** what's been archived for 14 days is deleted, or clear it yourself. An agent's conversation is kept, so it can still be resumed.
- **Live status** for every session, even an agent you start by typing `claude` in a terminal.
- **Panes and sets:** split sessions to any depth. Sessions made from splits stay together as a set. Side by side (⌃⌘B) shows a fan-out's sessions, or the ones you mark, in equal columns, then goes back to what you had. A new fan-out opens that way.
- **Terminals** sit beside agent sessions, and last the same way.
- **Sessions that start sessions:** `acmd new` run inside a session, by you or its agent, starts the new one in the same group, under the session that started it.
- **Harnesses:** run agents in Claude or Antigravity. Each harness has its own program, settings, other arguments and, for Claude, its own config folder, so two can use different accounts. Its settings are the flags used every day: the model, the effort, the permission mode, extra folders, skipping permissions and, for Antigravity, its sandbox. Any other flag goes in its other arguments.
- **Session ids:** each pane's bar shows the session's acmd id and its agent's id, shortened. Click one to copy it, or use Copy Session ID in its menu. Copy Transcript Path copies where its harness keeps the transcript.
- **Take over:** when a harness runs out of usage, continue the work in another. Press ⌥⌘O (or Take over from a session… in the palette), pick the session, then the harness: a new session starts in its folder, beside it. Or choose Take Over From… in a session's menu, and that session takes over. The new agent reads the old one's transcript, notes and plans, sums them up, and asks before it carries on. `acmd takeover <id> --harness agy` does it from a terminal.
- **Resume** a stopped or archived session, here or on a Remote host, or a Claude or Antigravity session acmd never ran.
- **Agent Remote Control:** start sessions with `--remote-control`, to use them from claude.ai, the Claude app or Antigravity.

**Workspaces, groups and folders**

- **Workspaces:** your top level, such as work or personal. Each has a name, a description, links to its docs or repos, and optionally a folder, where its new groups and sessions start. Show one workspace in the sidebar, or all of them. Every machine has a default workspace, named after it.
- **Groups:** named, coloured groups in the sidebar, which you can collapse, focus, archive and nest two levels deep. A session can also be in no group.
- **Folders:** a group with a path. New sessions and scheduled jobs in it start there.
- **Worktrees:** start any session in its own git worktree, on its own branch: ⌘B in ⇧⌘N's picker, or `acmd new --worktree [--branch fix-login]`. acmd runs your setup command in it and removes it when the session is deleted.
- **Fan-outs:** one prompt run in several harnesses, a session each, in its own worktree, to compare them. In the app, Fan-out… (⌥⌘N, or in the palette) takes the prompt, the folder and a row for each session; or `acmd fanout new --run claude:model=opus --run agy -- Fix the login bug`, here or on a Remote host. Each session's prompt waits until its agent is past any trust dialog, which you answer in its column. Or mark sessions you have and press ⌥⌘N to fan them out, or `acmd fanout new --session <id> --session <id> -- <prompt>`.

**Attention**

- **Inbox** (⇧⌘I): finished turns, questions, permissions and errors from every agent. Read, reply, answer or go to the session. A session's messages read as a thread, with your prompts and your answers.
- **Transcripts:** right-click a Claude or Antigravity session and choose View Transcript to read what its agent did, in its own window: your prompts, its replies, and each tool it ran with what it returned. It follows the session as it runs, and lists the sub-agents Claude started, each with a transcript of its own; the sidebar shows them under their session. `acmd transcript <id>` prints it in a terminal.
- **Changes:** press ⇧⌘G to see what changed in a session's folder beside its terminal: the files, flat or in folders, and each one's diff since the branch left the default one, with what isn't committed marked and a worktree picker when the repo has sibling worktrees. Right-click a file, a block or selected lines to ask the session's agent to explain it. In the terminal UI it's `d`.
- **Reply popup:** messages open in their own window over other apps, without taking your typing. Answer or reply from there.
- **Notifications** when a session needs you, fails or finishes a long turn, including background work Claude started.
- **Mute** a session or a group, so it opens no popup and posts no notification in this app.
- **Read aloud:** a local voice ([Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M) via ONNX Runtime) reads messages aloud on macOS, Linux, and Windows.
- **Dock and menu bar:** the unread count on the Dock icon, menus with every shortcut on macOS, and a menu bar icon that opens the Inbox, jobs, a new session or Settings from any app.

**Scheduled jobs** (⇧⌘J)

- Run a prompt on a schedule, chosen in a form or as cron, and shown in plain English with its next runs.
- Each run is a new session, in a folder or a new git worktree that acmd makes, runs a setup command in, and removes when the session is deleted. It runs with its harness's settings. A job can set its own model, effort, permission mode, extra folders and permission skipping instead.
- A job's runs go in a schedule group of their own. Runs that finish without needing you can be archived for you.
- Missed runs are shown, or run on wake. acmd can wake the Mac before a run.

**Navigation and editing**

- **Keyboard first:** the same list keys in the sidebar, Inbox, popup and Scheduled. ⌘1–9, ⇧⌘A for the next session that needs you, and ⌃⌘A to show or hide the app from anywhere.
- **Collapsed sidebar** (⌘B): a narrow strip that counts your agents by status, and your terminals. Click a count to go to the next one.
- **Shortcuts editor** (⌘/): every shortcut in one list, rebindable, with conflict checks.
- **Your editor:** open a session's folder in VS Code, Cursor, Zed, IntelliJ IDEA or your own command. ⌘-click a file path in a terminal to open it at that line.
- **Command popup** and a live **theme picker**, using Ghostty's themes.

**Remote sessions**

- Use another machine's sessions, groups and sets as if they were here: open, type, resume and get notifications. See [Remote sessions](#remote-sessions).
- Mutual TLS with pinned fingerprints, and the host approves each new client. Hosting is off by default.
- Disconnect a host without removing it, and connect it again later.

**acmd, the CLI**

- `acmd` opens the right UI: the Mac app or the Linux UI at a desktop, otherwise a terminal UI (over SSH, on Windows, or headless).
- Attach, answer, schedule, group and more from any terminal. `--host <name>` runs any command on a Remote host.
- Built for scripts: commands take ids (`acmd find` prints them), `--json` on every command, `acmd events` streams changes, and exit codes are documented. See [Scripting with acmd](#scripting-with-acmd).

**Settings and upkeep**

- **Settings** (⌘,): every setting in one window, backed by `config.toml`. A change applies straight away.
- **Upgrades:** the app upgrades acmd when it's older, and sessions keep running.
- **Release notes:** after an update, the app shows what changed once, with a link to each change's PR, and says first what to expect when a release breaks something. Help → Release Notes opens them again, and `acmd release-notes` prints them anywhere.
- **Bug reports:** open a filled-in GitHub issue, with a scrubbed daemon log if you choose.

**The web UI**

- Agent Command in a browser on this machine: sessions and their terminals, the Inbox, scheduled jobs, Settings and your Remote hosts. Turn it on with `acmd web on`, and open it with `acmd web open`. See [The web UI](#the-web-ui).

**Platforms**

- **macOS:** the native desktop app (`Agent Command.app`), the web UI, Read Aloud speech engine, and `acmd`.
- **Linux and WSL2:** the native desktop UI (`agent-command-ui`), Read Aloud speech engine, `acmd`, its terminal UI and the web UI.
- **Windows:** the native desktop UI (`agent-command-ui.exe`), Read Aloud speech engine, `acmd` with local ConPTY sessions and `libghostty-vt` (default shell: PowerShell 7 / Windows PowerShell), the terminal UI, and the web UI. Also supports `--client-only` mode for Remote hosts.

## Remote sessions

Pair another Agent Command with this one, and it shows this Mac's sessions, groups and sets as you have them here, opens them, types in them and gets their notifications, while they keep running here. The Mac with the sessions turns on **Hosting** (Settings → Remote, or `acmd remote hosting on`), and the other adds it as a known host by its address and fingerprint (`acmd remote add`). The two connect with mutual TLS, each pinning the other's fingerprint, and the host approves each new client. Hosting is off by default, and listens only on localhost until you choose otherwise.

To reach your machines from anywhere, acmd has Tailscale built in: turn it on (Settings → Remote → Tailscale, or `acmd remote tailscale on`) and sign in once on each machine, as the same Tailscale account. Your machines then find each other, one click adds a host, and a host lets in your own machines without a request. There's nothing else to install, and no port to open. [Over the internet with Tailscale](docs/remote-sessions.md#over-the-internet-with-tailscale) has the steps, and [Windows](docs/remote-sessions.md#windows) the ones for Windows.

[docs/remote-sessions.md](docs/remote-sessions.md) has a quick start for a local network, guides for the internet through Tailscale or Cloudflare Tunnel, your own certs, the security notes, every `acmd remote` command and exit code, and troubleshooting. Remote sessions are separate from Agent Remote Control, which is for claude.ai, the Claude app and Antigravity.

## The web UI

The web UI does in a browser what the Mac app does in its window. acmd's daemon serves it, so there's nothing more to install. It's off by default:

```sh
acmd web on               # at http://localhost:7434, until you turn it off
acmd web on --port 8080   # on another port
acmd web open             # open it in your browser
acmd web                  # is it on, and where
acmd web off
```

Settings → Web UI does the same in the Mac app. If another program has the port, the web UI doesn't start and says so: it never moves to another port by itself.

It's only for this machine, and only for you. It listens on localhost, there's no sign-in, and it refuses programs of other accounts and every other website. Sessions on your Remote hosts are in it too, through the daemon here. To use a machine's web UI from another one, [tunnel to it with SSH](docs/remote-sessions.md#a-hosts-web-ui-over-ssh).

Its shortcuts are its own, as browsers keep keys such as ⌘T and ⌘W for themselves: most are Alt+Shift and a letter. Alt+Shift+/ lists them, and you can change each one. [docs/features.md](docs/features.md#the-web-ui) has what differs from the Mac app.

## Scripting with acmd

Every command that reads or changes state takes `--json`, which prints the answer of the daemon op it runs, in the daemon's wire types (`internal/ipc`), and nothing else. A command that runs several ops prints one answer per line. `acmd events` follows the daemon as it changes: a snapshot, then each session, group, inbox item, job or setting added, updated or removed, one JSON event per line (`--types` to pick, `--since` to resume). Errors go to stderr as `{"error": {"code": "…", "message": "…"}}`. Commands take ids, never names or numbers in a list: `acmd list` shows each session's id, and `acmd find <name>` (or `acmd group find <name>`, `acmd workspace find <name>`) prints the ids of those whose name has it. How `acmd list` lays sessions out is its own flags' (`--mode`, `--sort`, `--desc`): the daemon keeps no view, and each client keeps its own.

`acmd list` filters too. Each filter is a flag, or `--filter key=value`, which is the same filter; `--filter` with no key is a text search. Different filters must all match, and one given twice matches either value:

| Key | Flag | Values |
|---|---|---|
| `on` | `--on` | `local`, `remote` (any Remote host), or a host's name |
| `resumable` | `--resumable` | what can be resumed: stopped sessions, here and on your hosts, and agents' sessions acmd never ran (no acmd id) |
| `harness` | `--harness` | a harness's name, such as `Work` or `Terminal` |
| `group` | `--group` | a group's id |
| `workspace` | `--workspace` | a workspace's id |
| `status` | `--status` | a status, such as `busy` or `waiting` (comma-separated, or repeated) |
| `archived` | `--archived` | `true`: include archived sessions |
| `text` | `--filter <text>` | text in the name, description, folder or group (`g:<text>` for the group only) |

```sh
acmd list --on studio --resumable --harness Work
acmd list --filter on=studio --filter resumable=true --filter harness=Work   # the same
```

`--on` filters the list here; `--host` (on every command) runs the whole command on that host instead. `acmd resume <id>` resumes a stopped session, or, by its agent session id as `acmd list --resumable` shows it, a session acmd never ran: here, or on the host it's on.

**`acmd` on its own** opens a UI. That's the app when this machine has one and you're at it: the Mac app, or the Linux UI on a desktop. Otherwise it's the terminal UI: over SSH, on Windows, or on a machine with no screen. `acmd --app` and `acmd --terminal` choose. The terminal UI lists the sessions here, then each host's, grouped as in the app's sidebar, with what's waiting:

- arrows or `j`/`k` move, and Enter attaches (Ctrl+] comes back to the list);
- `a` answers the selected session's prompt;
- `d` shows what changed in the selected session's folder, and `e` there asks its agent to explain it;
- `n` starts a session, here or on the selected session's host;
- `T` shows Tailscale: the link to sign in at, and your other acmds on the tailnet, to add as hosts with Enter;
- `/` filters, and `q` quits.

It follows changes as they happen, shows each notice, and rings the bell for the ones sent to this terminal.

When no app or terminal client shows a notice, the OS does, where there's a desktop: terminal-notifier or a notification on macOS, `notify-send` on a Linux desktop, and a toast on Windows (it names Windows PowerShell as its app, because acmd registers none of its own). A machine with no desktop shows none: the notice still reaches your terminal clients, or the machine you're using.

From any terminal, on macOS, Linux and Windows:

- **`acmd attach <id>`** attaches this terminal to a session, one here or a host's as `acmd list` shows it (`acmd attach $(acmd find api)`). Ctrl+] detaches. With `--host`, it picks among that host's own sessions.
- **`acmd inbox`** lists what's waiting: permission prompts, questions and finished turns, here and on your hosts. `acmd inbox answer <item> <option>` answers one, the item by its id (or `host:id`), by an option's number or text, or with a reply to a finished turn. `acmd inbox dismiss <item>` clears one.
- **`acmd watch`** prints each notice as it comes, one line each, and rings the bell (`--json`: one event per line).

While attach and watch run, they count as this machine's terminal client, so `notify.route = "one"` sends notices to the terminal you're using.

`--host <name>` (or `ACMD_HOST`) runs the command on a known Remote host instead of this Mac: `acmd --host studio list --json`. A paired machine can do on the host what you can, except admin ops (purge, init, Hosting and pairing, settings that run code) and what belongs to the host's own machine (speech, waking, hooks).

| Exit code | Meaning |
| -- | -- |
| 0 | Done |
| 1 | Failed, for any reason below doesn't cover |
| 2 | Usage: the command line doesn't make sense |
| 3 | A Remote host is unreachable |
| 4 | A Remote host is waiting for its user to approve this machine |
| 5 | A Remote host refused this machine |
| 6 | A Remote host's fingerprint isn't the one you pinned |
| 7 | A Remote host speaks another protocol version |
| 8 | Hosting is on, but can't listen on its port |
| 9 | Not found: no such session, group, job or host |
| 10 | Invalid: a bad name, value or schedule |
| 11 | Not supported: the host can't do that, or a paired machine may not |
| 12 | Not running: the session's terminal has ended |
| 13 | Partial: some of several sessions didn't change |
| 14 | Conflict: it changed while acmd was saving it; run the command again |
| 15 | A Remote host is disconnected: `acmd remote connect` connects it |

`acmd --help` lists them too.

## Install

acmd is the one program every machine needs. It runs the daemon, the sessions and the Claude Code hooks, and it's the CLI and the terminal UI. An app is a client of it, and optional. So there are two things you can install:

- **The app and acmd**, for a machine you sit at: the desktop app on macOS, Linux or Windows.
- **acmd only**, for a headless machine, one with no screen, or one you reach only from another. You use it with `acmd` and its terminal UI, or from another machine's app through [Remote sessions](#remote-sessions).

| | macOS 26 or later, Apple Silicon | Linux (amd64, arm64) and WSL2 | Windows 10 1803 or later, or 11 (amd64, arm64) |
| -- | -- | -- | -- |
| **The app and acmd** | [Homebrew cask](#the-app-and-acmd) or [`install.sh`](#acmd-only-with-the-install-script) | [`install.sh --mode both`](#acmd-only-with-the-install-script) | [Scoop (`agent-command`)](#windows) or [`install.ps1`](#windows) |
| **acmd only, with Homebrew** | [Homebrew formula](#acmd-only) | [Homebrew formula](#acmd-only) | No |
| **acmd only, with the install script** | [`install.sh`](#acmd-only-with-the-install-script) | [`install.sh`](#acmd-only-with-the-install-script) | [`install.ps1`](#windows) |
| **acmd only, with Scoop** | No | No | [Scoop (`acmd`)](#windows) |

**Homebrew, Scoop or the install script?** Each installs the same release. Scoop and the install scripts run `acmd init`; with Homebrew, acmd sets itself up the first time it runs. Homebrew and Scoop upgrade it with the rest of what they manage. The install scripts need no Homebrew, no Scoop, no sudo and no admin, and upgrade when you run them again. Use one of them per machine: two copies of acmd would mean two daemons, so an install script stops if acmd or the app from Homebrew or Scoop is installed.

### The app and acmd

macOS 26 or later, on Apple Silicon, with Homebrew:

```sh
brew install --cask brettmostert/tap/agent-command
```

Or without Homebrew and without `sudo` (installs `~/Applications/Agent Command.app` and `~/.local/bin/acmd`):

```sh
curl -fsSL https://raw.githubusercontent.com/brettmostert/agent-command/main/scripts/install.sh | sh -s -- --mode both
```

The cask installs the acmd formula. The first time the app opens, acmd sets itself up: it adds the Claude Code hooks (removing any old ones first) and the service. Agent Command isn't notarized, so the cask also clears macOS's quarantine flag for it. Run `acmd` to open it (over SSH it opens the terminal UI instead).

**Upgrade:**

```sh
brew upgrade agent-command
```

Homebrew upgrades only the app: it installs a cask's formula when it's missing, but never upgrades it. So when the app next opens and finds acmd older than itself, it runs `brew upgrade brettmostert/tap/acmd`, and the status bar says so while it runs. Within a minute, the daemon restarts on the new acmd by itself, and sessions keep running. If brew fails, the app's warnings say why; then run `brew upgrade acmd` yourself. The daemon looks for a newer release every few hours, and the app's status bar shows a dot when there is one; `acmd config set updates.check off` turns that off, and then nothing is fetched.

**Uninstall.** `brew uninstall --cask agent-command` removes the app only: acmd and its sessions keep running. `--zap` also removes the app's preferences and the wake rule. To remove acmd too, follow [Uninstall acmd](#uninstall-acmd).

### acmd only

Linux (amd64 and arm64), WSL2, or macOS 26 or later on Apple Silicon:

```sh
brew install brettmostert/tap/acmd
```

acmd sets itself up the first time it runs: any acmd command, the app or the Linux UI. It adds the Claude Code hooks and installs the service, which runs acmd's daemon from boot on Linux and WSL2 and from login on macOS (see [The service](#the-service)). `acmd init` does the same by hand, and is safe to rerun. Homebrew doesn't run it: its sandbox gives install steps a throwaway home folder. WSL2 is Linux here, and needs systemd turned on for the service. A headless Mac needs automatic login (System Settings → Users & Groups), since a launchd agent starts at login. To use the machine from another, see [A headless host](docs/remote-sessions.md#a-headless-host). Without a screen, `acmd` opens the terminal UI.

**Upgrade:**

```sh
brew upgrade acmd
```

Within a minute, the service's daemon restarts on the new version by itself, and sessions keep running.

**Uninstall.** See [Uninstall acmd](#uninstall-acmd).

### acmd only, with the install script

Linux (amd64 and arm64), WSL2, or macOS 26 or later on Apple Silicon, with no Homebrew and no sudo:

```sh
curl -fsSL https://raw.githubusercontent.com/brettmostert/agent-command/main/scripts/install.sh | sh
```

It downloads the latest release, checks its SHA-256, and installs acmd in `~/.local/share/agent-command/<version>`, with `acmd` and `agent-command` linked in `~/.local/bin`. Then it runs `acmd init`. If [gh](https://cli.github.com) is installed and logged in, it also checks the build's attestation. If acmd from Homebrew is installed, it stops: two copies would mean two daemons, so use `brew upgrade acmd` for that one.

**Upgrade:** run it again. Within a minute, the service's daemon restarts on the new version by itself, and sessions keep running.

**Options**, as flags (`curl … | sh -s -- --no-init`) or environment variables:

| Flag | Variable | What it does |
| -- | -- | -- |
| `--mode <m>` | `ACMD_MODE=<m>` | `headless` (daemon only), `client` (desktop app/UI + client daemon via `acmd init --client-only`), or `both` (daemon + desktop app/UI). Prompts interactively on a TTY when omitted. |
| `--version 0.96.0` | `ACMD_VERSION=0.96.0` | Installs that version, not the latest. |
| `--no-init` | `ACMD_NO_INIT=1` | Skips `acmd init`. |
| `--uninstall` | `ACMD_UNINSTALL=1` | Runs `acmd uninstall --yes`, then removes acmd, the desktop app/UI and their links. |
| — | `ACMD_APP_DIR=<dir>` | macOS: folder for `Agent Command.app` (default `~/Applications`). |

### Cross-platform desktop UI (`app-desktop/`)

Agent Command ships a single native desktop UI (`app-desktop/`, built in Rust with [Rune](https://github.com/anomalyco/rune) and `libghostty-vt`) for macOS, Linux and Windows.

- **macOS:** installed as `/Applications/Agent Command.app` via `brew install --cask brettmostert/tap/agent-command`, or as `~/Applications/Agent Command.app` via `scripts/install.sh --mode both|client` (no Homebrew or `sudo` needed).
- **Linux & Windows:** installed with the unified installer (`scripts/install.sh --mode both|client` or `scripts/install.ps1` with `$env:ACMD_MODE = "both"` / `"client"`).
- **Build from source:** requires the pinned Rust toolchain (`app-desktop/rust-toolchain.toml`) and `libghostty-vt` (`scripts/build-ghostty.sh --prebuilt` on macOS or `scripts/build-ghostty.sh` on Linux):

```sh
make desktop          # builds ./dist/agent-command-ui
make app              # macOS: builds signed ./dist/Agent Command.app
make lint-desktop     # Rune pin check, wire drift, rustfmt, clippy
make test-desktop     # workspace unit tests + >= 80% LLVM coverage gate
make test-desktop-ui  # audits all 16 headless Rune UI scenes (0 warnings)
```

### The service

`acmd init` installs the service, which runs acmd's daemon as you: a launchd agent on macOS (`~/Library/LaunchAgents/com.brettmostert.agent-command.daemon.plist`), which starts it at login, and a systemd user unit on Linux and WSL2 (`~/.config/systemd/user/agent-command.service`), which starts it at boot with lingering on. Sessions keep running when it restarts. `acmd service status` says whether it's installed and running, `acmd service install` puts it back, and `acmd service uninstall` removes it; without it, the daemon starts when something needs it. WSL2 needs systemd turned on (`[boot] systemd=true` in `/etc/wsl.conf`, then `wsl --shutdown`). `acmd daemon restart` and `acmd daemon stop` go through the service.

`acmd doctor` checks the setup, and `acmd doctor --fix` re-adds the hooks and replaces a stale daemon. `acmd doctor --json` prints the daemon's health list: the same warnings the app shows, each with its fix.

### Uninstall acmd

Run `acmd uninstall` first: it ends running sessions, stops the daemon, removes its service and the hooks, and asks whether to keep your sessions and settings (`--keep-data=false` deletes them). Then remove acmd the way you installed it: `brew uninstall acmd`, after removing the app if it's installed (Homebrew has no way for a formula to run `acmd uninstall` itself). With the install script, `--uninstall` does both steps: it runs `acmd uninstall --yes`, which keeps your sessions and settings, then removes acmd. After an uninstall, Claude sessions can still be resumed, and with your data kept, terminals come back as new shells in the same folders.

### Windows

Agent Command on Windows (Windows 10 1803 or later, or Windows 11), with [Scoop](https://scoop.sh):

```powershell
scoop bucket add brettmostert https://github.com/brettmostert/scoop-bucket
scoop install agent-command   # desktop UI + acmd client daemon (amd64)
# Or daemon/CLI only (amd64 and arm64):
scoop install acmd
```

Or, with no Scoop and no admin, in PowerShell:

```powershell
irm https://raw.githubusercontent.com/brettmostert/agent-command/main/scripts/install.ps1 | iex
```

The install script prompts for **Both** (desktop UI + client daemon), **Headless** (daemon only), or **Client only** when run interactively (or set `$env:ACMD_MODE = "both"` / `"headless"` / `"client"`). It installs into `%LOCALAPPDATA%\Programs\agent-command\<version>`, points `current` there, puts `current` on your PATH and runs `acmd init`. Run it again to upgrade. If acmd from Scoop is installed, it stops: use `scoop update acmd agent-command` for Scoop installs. `irm … | iex` takes no arguments, so its options are the environment variables above: for example `$env:ACMD_UNINSTALL = 1` before it removes acmd.

On Windows `acmd` runs local sessions via ConPTY with `libghostty-vt` (defaulting to PowerShell 7 if installed, else Windows PowerShell) and can also host or connect to Remote machines (`acmd init --client-only` opts into client-only mode). Pair with a Remote host as in [Windows](docs/remote-sessions.md#windows): over Tailscale it's `acmd remote tailscale on`, a sign-in as the same Tailscale account as the host, then `acmd remote tailscale add acmd-<host>`. The install runs `acmd init`, which adds a logon task in Task Scheduler (`Agent Command daemon`) that starts the daemon hidden at logon, as you, with no password stored. `acmd` keeps its files in `%LOCALAPPDATA%\agent-command`, which only you can open. `scoop update acmd agent-command` upgrades it and restarts the daemon, and `scoop uninstall acmd` removes the task. WSL2 is Linux: use brew or `install.sh` there.

<details>
<summary>Manual download</summary>

Download `AgentCommand.zip`, `acmd-<version>-darwin-arm64.tar.gz` and `checksums.txt` from the releases in [brettmostert/homebrew-tap](https://github.com/brettmostert/homebrew-tap/releases), then:

```sh
shasum -a 256 -c --ignore-missing checksums.txt
unzip AgentCommand.zip
mv "Agent Command.app" /Applications/
xattr -dr com.apple.quarantine "/Applications/Agent Command.app"
tar -xzf acmd-*-darwin-arm64.tar.gz
# Put acmd-<version>/bin and libexec side by side somewhere on your PATH, then:
acmd init
```

The app runs `/opt/homebrew/bin/acmd`, or the acmd that opens it (`acmd`).
</details>

## Development

Requires Go (version from `go.mod`), Xcode, and the Zig version Ghostty's pinned release asks for. The web UI's page needs Node (version from `app-web/.node-version`): without it, acmd still builds, and its web UI says it has no page.

```sh
make help                # list targets
make ci                  # lint, test (race + coverage), vuln, build
scripts/build-ghostty.sh # build libghostty once
make app                 # build "dist/Agent Command.app"
make desktop             # build "./dist/agent-command-ui" (cross-platform Rust/Rune UI)
make web                 # build the web UI's page, which acmd embeds
```

See [CONTRIBUTING.md](CONTRIBUTING.md) for the workflow and release process.

## License

[MIT](LICENSE)
