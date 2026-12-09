# Features in detail

The [README](../README.md#features) lists what Agent Command does. This page says how each part works in the macOS app. For the CLI, see [Scripting with acmd](../README.md#scripting-with-acmd). For Remote sessions, see [remote-sessions.md](remote-sessions.md).

## Sessions

- **Sessions that last:** closing a pane only detaches. Only archiving ends a session, and agents can be unarchived and resumed.
- **Clearing the archive:** acmd deletes what's been archived longer than `archive.clear_after`: archived sessions, and archived groups and workspaces with nothing left in them. It's 14 days unless you change it in Settings → General ("Clear the archive after") or with `acmd config set archive.clear_after 720h`, and "Never" (`0`) keeps everything. To clear it yourself, an archived session's menu has **Delete…**, and the Archived header's menu has **Clear Archive…**. From a terminal, `acmd purge` (with `--older-than 30d` to keep newer ones). Deleting a group's last archived session deletes the group too, if it's archived. An agent's conversation is kept, so you can still resume it from Resume session. Each host clears its own archive.
- **Runs in the background:** closing the main window keeps the app running, so the popup and Dock badge still work. Click the Dock icon to bring the window back, and press ⌘Q to quit.
- **Live status** in the sidebar: busy, waiting on you, done, paused or error. That includes an agent you start by typing `claude` in a terminal.
- **Panes:** split sessions horizontally and vertically to any depth. Sessions created with splits stay together as a set.
- **Transcripts:** right-click a session and choose **View Transcript** to read what its agent did, in a window of its own. Your prompts and its replies show as Markdown. Each of your prompts starts a turn, and the tools the agent ran in it fold into one line under the prompt, such as "14 tools · 1 failed · 2m 10s", with how long they ran. Each prompt and reply shows its time, and hovering a time shows its full date to the second. Click the tools line to list them, one line each, such as "Bash: go test ./…", and click a tool to see when it ran, how long it took, what it was given and what it returned. Claude's thinking and its own bookkeeping are left out. The window opens at the newest entry, loads older ones as you scroll up, and keeps following the session while it runs. You can open one for each session, a host's included. From a terminal, `acmd transcript <id>` prints it, with `--follow` to keep printing, `--full` for each tool's input and result, and `--lines` for the last entries only. Claude and Antigravity sessions both have one; a terminal has no agent, unless you started one in it. acmd reads Antigravity's from the transcript files it keeps for each conversation. Their format isn't documented, so a step acmd can't read shows as skipped. A host on an older acmd can't send its sessions' transcripts, so the menu item is greyed out for them.
- **Sub-agents:** when Claude hands work to a sub-agent (its Agent tool), the sidebar shows a line under the session, such as "3 sub-agents · 1 running". Click it to list them: what each was asked, and whether it's running, done or stopped. Click one to open its transcript in a window of its own. A session's transcript lists its sub-agents at the top, and each Agent line has an **Open sub-agent** button. Only the current conversation's sub-agents are listed: a `/clear` starts the list again. A sub-agent runs inside Claude, so it has no terminal of its own. From a terminal, `acmd transcript <id>` ends each Agent line with the sub-agent's id, `acmd transcript <id> --agent <sub-agent id>` prints that sub-agent's transcript, and `acmd find --agents <text>` finds sub-agents by what they were asked. A host on an older acmd doesn't send its sessions' sub-agents.
- **Harness names:** each session's harness ("Claude", "Work", "Terminal") shows under its status in the sidebar, and after its status over its pane. A host's session shows the host's name for its harness.
- **Resume** a session from the palette's Resume session: the stopped and archived sessions here and on your Remote hosts, and Claude and Antigravity sessions acmd never ran (one from a plain terminal, or a purged one). **Where** at the top (All, Local, Remote or a host, as the sidebar has it; Tab moves through it) picks which machines to list. A search matches the name first, then the id, then the folder. A session resumes on the machine it's on. Paste an agent's session id to look it up.
- **Agent Remote Control:** when it's on, every Claude and Antigravity session starts with `--remote-control`, so you can use it from claude.ai, the Claude app or Antigravity. Turn it on in Settings or with `acmd agent-remote-control on`.

## Workspaces

- **A workspace** is your top level, above groups and folders, such as work or personal. It has a name, a description, links (a URL and, if you like, a name) to its docs or repos, and optionally a folder. Without a folder it's virtual.
- **The default workspace:** every machine has one, named after it. This Mac shows it as "MacBookPro (local)", and a host's shows as "studio (remote)". You can rename it, but not archive it. Everything you had before workspaces is in it.
- **Everything is in one workspace:** every group, folder and session, archived ones too. A session in a group is in its group's workspace, and each workspace has its own "No group" line.
- **The picker** at the top of the sidebar shows **All workspaces**, each under its own header with its groups and No group line, or one workspace, which looks as the sidebar did before. ⌃⌘↓ and ⌃⌘↑, or the palette, go through them. A workspace's header collapses, and its menu has its **Links ▸**, **Edit Workspace…** and **Archive Workspace…**. Which one shows, and what's collapsed, is this app's own.
- **New Workspace…** is in the picker, the groups ▾ menu and the palette. Its form takes the name, the description, the folder and the links.
- **Its folder cascades:** a new session with no closer folder (a folder's path, or a group's latest session) starts in its workspace's folder, made if it's missing. **New Folder…** starts there too.
- **Moving:** **Move to Workspace ▸** in a group's or a session's menu, or the palette, or dropping on a workspace's header or its No group line. A group takes the groups and sessions in it. Things move only within their own machine. Group names are unique within a workspace.
- **Archiving** a workspace archives its groups and sessions, after a confirmation, and running sessions stop. In the Archived section, what's archived stays under its workspace. **Unarchive Workspace** brings it back with the groups archived with it, and **Unarchive Workspace and Sessions** with its sessions too. A workspace has no Delete: an archived one goes when nothing is left in it.
- **Unarchiving** a group or session puts it back in its own workspace, which comes back too if it's archived. **Unarchive Into ▸** puts it in another workspace, or a new one.
- **Scheduled jobs:** a job's form has a **Workspace**, once there's more than the default: its schedule group is there.
- **From a terminal:** `acmd workspace list|find|create|edit|archive|unarchive|move`, `acmd group workspace <group id> <workspace id>`, and `--workspace <id>` on `acmd new`, `move`, `unarchive`, `list`, `group create`, `group unarchive` and `schedule add|edit`. The terminal UI's `w` goes through the workspaces.
- **On a host:** a client sees every workspace on the host, whatever its pairing's scope.

## Groups and folders

- **Groups** have a name and a colour. Create, rename, recolour and reorder them, by dragging, from a menu or from the palette. Drag sessions into them, or use a menu, the palette or `acmd move`. Marked sessions move together, with their sets.
- **Collapse** a group to its header, which shows how many sessions it has and the most urgent status in it. **Focus** a group to collapse the others.
- **Mute** a group to keep every session in it quiet, including ones added later. See **Mute** under the popup and notifications below.
- **No group:** a session can be in no group. Those sessions sit at the bottom of the sidebar, under a dimmed "No group" line.
- **Folders** are groups with a path. New sessions and scheduled jobs in a folder start in its path. A folder's header shows its path under its name. A group's menu has **Make Folder…**, and a folder's has **Change Path…** and **Make Group**.
- **Nesting:** a group or folder can be inside another, two levels deep. **Move Into ▸** and **Move to Top Level** are in a group's menu and the palette.
- **Schedule groups** hold a scheduled job's runs, one group for each job, with a clock for its icon. Its name is the job's. Move it, recolour it or archive it like any group, but nothing moves into it or out of it: a run leaves it only by being archived. Rename the job to rename it, and delete the job to delete it.
- **Colours:** the theme's 12, 12 fixed colours, or **Custom…**. New groups take the theme's colours in turn, and a new child starts in its parent's colour.
- **Archive** a group to archive it and all its sessions at once, after a confirmation. **Delete** a group to archive its sessions. To keep a session, move it out first.
- **⌘N** starts a session where you are, without asking: in the selected session's folder, or the selected group's path, or the workspace's folder, on its host. It asks for a folder only when it can't tell one. ⌘T does the same for a terminal. **⇧⌘N** picks the harness, where it runs, its group and its folder.

## Attention

- **Inbox** (⇧⌘I) with what your agents have sent you: finished turns, questions, permissions and errors. Read, reply, answer or go to the session, by session, by set or as one queue. A session's messages read as a thread, oldest at the top: your prompts, whether typed in the session or sent from the Inbox, between what the agent sent, the option you picked on a permission, and your answer to a question, whether picked in the Inbox or given in the session. Terminal sessions have no agent, so nothing they're sent is kept.
- **Reply popup:** when you're in another app, what your agents send opens in a window over everything, without taking your typing. Click another app and it drops behind so you can carry on; a new message brings it back. Click it or press ⌃⌘O to use it, and ⌃⌘O opens it from any app. The bell can keep it always on top over a dimmed screen instead. Move through the queue, then answer, reply or go to the session. Turn it off with ⌥⌘I or the bell in the status bar, which also chooses what opens it. While it's off, or for what it doesn't open, you get notifications instead.
- **Notifications** when a session needs you, fails or finishes a long turn. Work Claude runs in the background counts too: when a 10-minute build it started in the background finishes, you hear about it, and until then its row says `done · background work`. Clicking one opens that session. After quitting with ⌘Q, they still appear, but a click can't open the session.
- **Mute** a session or a group from its menu or the command popup, or with the **Mute notifications** checkbox when you make it. A muted session never opens the popup and never posts a notification. It still shows in the Inbox, the sidebar and the Dock count. Muting a group mutes every session in it, and the groups inside it. A crossed-out bell marks what's muted. Each app keeps its own list: muting here doesn't mute anywhere else.
- **Read aloud:** a local voice ([Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M) on MLX) reads messages in the popup, the Inbox and the agent view, with the speaker button or ⇧⌘S. Turn it on from the bell, which downloads the model (about 360 MB). The popup can read each message as it's shown. American English voices only for now.
- **Dock icon:** shows how many messages are unread, and its right-click menu opens the Inbox. Clicking it brings up the popup if that's open, otherwise the main window.
- **Menu bar icon:** opens the app, the Inbox (with how many messages are waiting), Scheduled Jobs, a new Claude session, Settings and the keyboard shortcuts, and turns the reply popup on or off, from any app, even with the window closed. Turn it off in Settings → General.

## Scheduled jobs

Open them with ⇧⌘J, or **Scheduled** in the status bar.

- **When:** choose how often (every few minutes or hours, every day, weekdays, days of the week or of the month, or once) and when, and the form writes the cron. Or type cron, and the choices follow it. Either way it shows the schedule in plain English and its next runs.
- **Where:** each run is a new session, in a folder or in a new git worktree of a repo so it can't touch your own work. See **Worktrees** below.
- **Group:** a job's runs go in its schedule group, named after the job. The job's **Group** says where that group sits: at the top, or inside a group or folder. Moving the schedule group in the sidebar changes it too. Deleting the job archives its schedule group and its runs.
- **Archive finished runs:** turn it on for a job, and a run that finishes without needing you is archived, with no notification. A run that asked you something, failed or was interrupted stays, so you see it. The run's history says which were archived.
- **The prompt:** write it in a Markdown editor with a toolbar, shortcuts and a preview, or point it at a Markdown file that's read at each run.
- **Settings:** each run uses its harness's settings. A job can set its own instead: the model, the effort, Claude's permission mode or Antigravity's mode, extra folders, skipping permissions and, for Antigravity, its sandbox. An empty one shows the harness's value it uses. `acmd schedule add` and `edit` take them as `--set key=value`.
- **Runs:** each run is a session like any other, with a clock beside its name in the sidebar and the Inbox. Its tooltip names the job. acmd's daemon runs them, so they run with the window closed, and its service starts it at login, so they run after a restart too.
- **Missed runs:** runs the Mac sleeps through show as missed, or run when it wakes if the job says so.
- **Waking the Mac:** acmd can wake the Mac two minutes before a run, for every job or the jobs you choose. Turn it on from the warning the app shows while jobs can't wake the Mac, from **Wake the Mac** below the job list, when acmd first sets itself up in a terminal, at the end of `acmd init`, or with `acmd schedule wake on`. It asks for your password once, to add a sudoers rule (`/etc/sudoers.d/agent-command`) that lets you set and cancel acmd's own wakes, and nothing else, without one. The Mac stays awake while a woken run works. A MacBook with its lid closed on battery may not wake. `acmd schedule wake off` clears acmd's wakes and removes the rule, as does `acmd uninstall`.
- **From the terminal:** `acmd schedule` lists, adds, edits, pauses, resumes, runs and deletes jobs (`acmd schedule add "Morning triage" --cron "0 9 * * 1-5" --prompt "Triage new issues" --auto-archive`), and `acmd schedule explain "<cron>"` says a schedule in English. `--group <id>` puts its schedule group in a group or folder.

## Worktrees

- **acmd makes them:** a session that runs in a new worktree gets one from `git worktree add`, made from the folder's current commit, on a new branch `acmd/<name>`. A taken name gets `-2`, `-3` and so on. The session starts in the same place inside the repo as its folder. Claude trusts a worktree of a repo it already trusts, so it doesn't ask again.
- **Where they go:** `~/.local/state/agent-command/worktrees/<repo>/<name>`, or a folder of your own in Settings → General → Worktrees, or with `acmd config set worktrees.folder ~/worktrees`.
- **A setup command** runs in each new worktree before its agent starts, such as `npm ci`. Its output shows in the session. If it fails, the agent doesn't start, and the session shows an error. A folder's command comes first, then its parent folder's, then its workspace's, then the one in Settings. Set a folder's from its menu (**Worktree Setup Command…**), a workspace's in its form, and the global one in Settings → General → Worktrees. From a terminal: `acmd group setup <folder id> <command>`, `acmd workspace setup <workspace id> <command>` and `acmd config set worktrees.setup <command>`, with `--clear` to remove a folder's or workspace's. Setting one needs admin rights on a host, since it runs on the host.
- **Deleting a session** removes its worktree, with `git worktree remove`. Its branch is kept. A worktree with changes that aren't committed stays, and acmd says so.
- **On a host:** a Remote host makes its sessions' worktrees on itself, with its own settings.

## Navigation and editing

- **Keyboard:** click a session or press ⇧⌘B to move the keyboard to the sidebar. The sidebar, the Inbox, the popup and Scheduled share their list keys:
  - the arrow keys, ⌃J and ⌃K, or j and k move;
  - X marks, and Return opens;
  - Tab goes to the next that needs you (a session in the sidebar, an unread message in the Inbox);
  - ⌫ dismisses or deletes, and Esc goes back.

  In the sidebar, 1 to 9 open that session. ⌘R renames and ⇧⌘⌫ archives, acting on what's marked, the row in the sidebar, or the session you're in. For a session added from a Remote host, ⌥⌘⌫ removes it from this Mac and leaves it running there. In Scheduled, the same keys edit and delete the job, and ⌘W closes the Inbox or Scheduled. Renaming several numbers them: `name - 1`, `name - 2`.
- **Going to a session:** ⌘1 to ⌘9 show a session, counting down the sidebar, from anywhere in the app. ⇧⌘A goes to the next one that needs you: waiting, then errors, then finished turns you haven't seen. ⌃⌘A brings the app forward from any app, and hides it again when you're in it.
- **Keyboard shortcuts** (⌘/, or **Keyboard Shortcuts** in the Help menu): every shortcut in one list, grouped by where it works. `acmd keys` prints the same list in a terminal (`--markdown` or `--json` too). Click **+** beside one and press a key to add or change it, **×** on a key to remove it, or the arrow to put back the default. It says when two actions share a key, and won't take a key that would stop a terminal or a text field getting it.
- **Your editor:** ⇧⌘E (or **Open in Editor** in a session's menu, the File menu or the command popup) opens the session's folder in the editor chosen in Settings → Editor: VS Code, Cursor, Zed, IntelliJ IDEA or your own command. ⌘-click a file path in a terminal, such as `src/app/main.swift:42` in Claude's output, and it opens at that line, in the session's folder's window. A path is only ever opened in your editor, never run. From a terminal: `acmd open <session>` and `acmd edit <file[:line[:col]]>`.
- **Command popup** and a live **theme picker**, using Ghostty's themes.

## Settings and upkeep

- **Settings** (⌘,): every setting in one window.
  - **General:** open at login, the menu bar icon, release notes after updates, Agent Remote Control for new sessions, when to clear the archive, and warnings you dismissed.
  - **Harnesses:** what sessions and jobs run in: add, rename and remove them. Each is Claude or Antigravity with its own name, program, settings and other arguments. Each Claude harness has its own folder (`CLAUDE_CONFIG_DIR`, with a folder picker and New Folder), so two can be signed in to different accounts. `acmd harness` does the same from a terminal.
    - **Settings** are the flags used every day, or that change the most. Claude has Model, Effort, Permission mode, Extra folders (`--add-dir`) and Skip permissions (`--dangerously-skip-permissions`). Antigravity has Model, Effort, Mode, Extra folders, Skip permissions and Sandbox (`--sandbox`). Every session the harness starts or resumes runs with them. `acmd harness settings` lists them, and `acmd harness add` and `set` take them as `--set key=value`.
    - **Other arguments** are any other flags, such as Claude's `--chrome` or `--agent`. They can't hold a flag that has a setting, nor one acmd sets itself, such as `--resume`, `--session-id`, `--name` or `--print`: saving says why.
  - **Notifications:** what to be told about, how long a turn must take, how often per session, and the sound.
  - **Reply Popup:** on or off, what opens it, its style, and reading aloud.
  - **Read Aloud:** speech on or off, the voice, the speed and a sample.
  - **Scheduled Jobs:** waking the Mac.
  - **Appearance:** the theme, and the terminal's font and size.
  - **Keyboard:** the shortcuts list.
  - **Editor:** where `acmd` opens folders.
  - **Remote:** Hosting, this Mac's identity, clients and known hosts for Remote sessions.
  - **Advanced:** checking and repairing the setup, and the settings files.
- **The settings file:** acmd's settings live in `~/.config/agent-command/config.toml`, which `acmd config show` lists and `acmd config set` changes (`acmd config set notify.cooldown 1m`). The daemon is the file's only writer and keeps its comments. A change, in the app, with `acmd` or by hand, applies straight away.
- **Setup:** acmd sets itself up the first time its daemon starts, whether the app, the CLI or a hook starts it: it adds the Claude Code hooks and the service. `acmd init` does the same by hand.
- **Upgrades:** when the app finds acmd older than itself, it upgrades it, and the daemon restarts on the new version while sessions keep running. See [Install](../README.md#install).
- **Release notes:** after an update, the app shows what changed, once, in a popup over its window. The versions you haven't seen come first, then every earlier one, and each change links to its PR. A breaking release has a BREAKING badge and says what to expect. "Don't show again" is ticked by default; untick it to see them again next launch. Help → Release Notes and "Release notes" in the command popup open them again, and Settings → General turns them off. `acmd release-notes` (`--since 0.103.0`, `--json`) prints the same notes on any platform.
- **Report a bug or request a feature** from the Help menu or the command popup. It opens a filled-in GitHub issue in your browser for you to submit. A bug report can include the last 200 lines of the daemon log, with secrets, your account name and your home folder taken out, and you see what will be included first.
