import Foundation

/// What a command palette entry does. The app carries it out; the list itself is
/// worked out here, from what's showing, so it can be checked without a window.
/// What a split starts: a terminal, the agent ⌘N starts, or what you pick.
nonisolated enum SplitKind: Equatable {
    case terminal, agent, ask
}

nonisolated enum PaletteAction: Equatable {
    case rename([Session])
    case archive([Session])
    case moveOut(sessionID: String)
    case copy(String)
    case select(sessionID: String)
    case nextAttention
    case newSession(harness: String) // a Harness's id
    /// Asks which harness, then the folder.
    case chooseHarness
    case resume
    /// Asks which session to take over from, then the harness to continue in.
    case takeOver
    /// Asks which session this one takes over from.
    case takeOverInto(Session)
    case split(SplitDirection, SplitKind)
    /// Asks for a group's name, and makes it with these sessions in it.
    case newGroup([Session])
    /// Moves sessions (with their sets) to a group, by id.
    case moveToGroup([Session], group: String)
    /// Opens one group and collapses the others, by key; nil leaves focus.
    case focusGroup(String?)
    /// Asks, then archives a group and its sessions, by key.
    case archiveGroup(String)
    /// Takes sessions out of their group.
    case moveToNoGroup([Session])
    /// Asks for a folder's path, then its name, and makes it with these sessions in it.
    case newFolder([Session])
    /// Opens the New Fan-out form.
    case newFanOut
    /// Asks for a path, and makes a group a folder there, or changes a folder's, by key.
    case chooseGroupPath(String)
    /// Makes a folder a group again, by key.
    case clearGroupPath(String)
    /// Puts a group inside another, by keys; nil is the top.
    case nestGroup(String, into: String?)
    /// Shows one workspace in the sidebar, by key; nil shows them all.
    case showWorkspace(String?)
    /// Asks for a new workspace's name, description, folder and links.
    case newWorkspace
    /// Edits a workspace, by key.
    case editWorkspace(String)
    /// Asks, then archives a workspace and what's in it, by key.
    case archiveWorkspace(String)
    /// Moves sessions to a workspace's No group, by its key.
    case moveToWorkspace([Session], workspace: String)
    /// Moves a group, with what's in it, to a workspace's top, by keys.
    case moveGroupToWorkspace(String, workspace: String)
    /// Opens a workspace's link.
    case openLink(WorkspaceLink)
    case closePane
    case focus(FocusDirection)
    case equalizePanes
    /// Shows the marked sessions, or the fan-out's, side by side; or goes back.
    case sideBySide
    /// A Ghostty binding run on the pane that's showing.
    case screen(binding: String)
    case inbox
    case inboxFor(Session)
    case scheduled
    case toggleSpeech
    case toggleReading
    case toggleAgentRemoteControl
    /// Hosting, for Remote sessions: other Agent Commands connecting to this one.
    case toggleHosting
    case remoteSettings
    /// Remote on or off for this Mac's sessions.
    case setRemote([Session], Bool)
    /// Mutes or unmutes sessions in this app (MuteList).
    case setMuted([Session], Bool)
    /// Mutes or unmutes a group in this app, by key.
    case setGroupMuted(String, Bool)
    /// Removes sessions added from a host that it no longer has.
    /// The Remote Hosts browser.
    case remoteHosts
    /// ⌘⇧N with this host chosen.
    case newOnHost(String)
    case togglePopupReading
    case togglePopup
    case popupStyle(ReplyPopupStyle)
    case popupOpens(PopupOpens)
    case themes
    case focusSidebar
    case toggleSidebar
    case report(ReportKind)
    case shortcuts
    case releaseNotes
    case openInEditor(Session)
    case changes(Session)
    case settings
    case quit
}

nonisolated struct PaletteEntry: Equatable {
    let section: String
    let title: String
    var shortcut = ""
    /// Tells apart entries whose section and title are the same.
    var key = ""
    /// The session it goes to, whose mark it shows, as the sidebar does.
    var session: Session? = nil
    let action: PaletteAction
}

/// What the palette's list depends on.
struct PaletteState {
    /// The sessions the commands act on: the selection, or the session showing.
    var targets: [Session] = []
    var sessions: [Session] = []
    /// Whether a session needs you, for the attention command.
    var needsYou = false
    var setMembers: [[String]] = []
    /// The groups sessions can move to.
    var groups: [SessionGroup] = []
    /// The group the commands act on: the one selected, else the session's.
    var group: SessionGroup?
    /// The group you focused.
    var focusedGroup: SessionGroup?
    /// The live workspaces, and the one the sidebar shows (nil: all of them).
    var workspaces: [Workspace] = []
    var shownWorkspace: Workspace?
    /// What this app has muted.
    var muted = MuteList()
    var paneCount = 0
    /// Whether side by side is showing, and how many sessions it would show.
    var sideBySide = false
    var sideBySideCount = 0
    /// Sessions marked in the sidebar: two or more, and Fan-out… fans them out.
    var markedCount = 0
    /// Whether a terminal is showing, for the Screen commands.
    var showsScreen = false
    var speechOn = false
    var speaking = false
    var agentRemoteControl = false
    var hostingOn = false
    /// The known Remote hosts' names.
    var hosts: [String] = []
    /// What ⌘N starts, whose entry shows the shortcut; nil asks first.
    var defaultHarness: Harness? = .claude
    var popupReads = false
    var popupOn = true
    var popupStyle = ReplyPopupStyle.window
    var popupOpens = PopupOpens.needsYou
    /// Where the shortcuts shown come from.
    var keys = Keymap.shared
}

enum Palette {
    static let screenCommands: [(title: String, shortcut: String, binding: String)] = [
        ("Clear screen", "⌘K", "clear_screen"),
        ("Scroll to top", "⌘↖", "scroll_to_top"),
        ("Scroll to bottom", "⌘↘", "scroll_to_bottom"),
        ("Select all", "⌘A", "select_all"),
        ("Paste", "⌘V", "paste_from_clipboard"),
        ("Increase font size", "⌘=", "increase_font_size:1"),
        ("Decrease font size", "⌘-", "decrease_font_size:1"),
        ("Reset font size", "⌘0", "reset_font_size"),
    ]

    /// Moving sessions to each group none of them is in already, to a new one,
    /// and out of their group when any is in one. None when one is a scheduled
    /// job's run: nothing moves into or out of a schedule group.
    static func groupEntries(_ sessions: [Session], section: String, groups: [SessionGroup]) -> [PaletteEntry] {
        guard !sessions.contains(where: { SidebarLayout.inScheduleGroup($0, groups: groups) }) else { return [] }
        var list: [PaletteEntry] = []
        let hosts = Set(sessions.map(\.hostName))
        for group in SidebarLayout.orderedGroups(groups) where hosts == [group.host] && group.takesMoves && !sessions.allSatisfy({ $0.groupKey == group.key }) {
            list.append(PaletteEntry(section: section, title: "Move to \(group.title)", key: group.key,
                                     action: .moveToGroup(sessions, group: group.key)))
        }
        list.append(PaletteEntry(section: section, title: "Move to a new group…", action: .newGroup(sessions)))
        list.append(PaletteEntry(section: section, title: "Move to a new folder…", action: .newFolder(sessions)))
        let live = Set(SidebarLayout.orderedGroups(groups).map(\.key))
        if sessions.contains(where: { $0.groupKey.map(live.contains) ?? false }) {
            list.append(PaletteEntry(section: section, title: "Move to No Group", action: .moveToNoGroup(sessions)))
        }
        return list
    }

    /// Unmute when every session is muted itself, else Mute. None when their
    /// groups mute them all: unmuting the group is what helps.
    static func muteEntries(_ sessions: [Session], section: String, state: PaletteState) -> [PaletteEntry] {
        let reasons = sessions.map { state.muted.reason(session: $0, groups: state.groups) }
        if reasons.allSatisfy({ $0 == .group }) { return [] }
        if reasons.allSatisfy({ $0 != nil }) {
            return [PaletteEntry(section: section, title: "Unmute", action: .setMuted(sessions, false))]
        }
        return [PaletteEntry(section: section, title: "Mute", action: .setMuted(sessions, true))]
    }

    /// What can be done right now: the list depends on what's showing.
    static func entries(_ state: PaletteState) -> [PaletteEntry] {
        let keys = state.keys
        var list: [PaletteEntry] = []
        let targets = state.targets
        let current = targets.count == 1 ? targets[0] : nil
        if targets.count > 1 {
            let section = "\(targets.count) sessions"
            list.append(PaletteEntry(section: section, title: "Rename…", shortcut: keys.label(.rename), action: .rename(targets)))
            list.append(PaletteEntry(section: section, title: "Archive…", shortcut: keys.label(.archive), action: .archive(targets)))
            list += remoteEntries(targets, section: section, keys: keys)
            list += muteEntries(targets, section: section, state: state)
            list += groupEntries(targets, section: section, groups: state.groups)
            list += workspaceEntries(targets, section: section, state: state)
        }
        if let session = current {
            let section = "\(session.harnessTitle) session"
            list.append(PaletteEntry(section: section, title: "Rename…", shortcut: keys.label(.rename), action: .rename([session])))
            list.append(PaletteEntry(section: section, title: "Archive…", shortcut: keys.label(.archive), action: .archive([session])))
            list += remoteEntries([session], section: section, keys: keys)
            list += muteEntries([session], section: section, state: state)
            list += groupEntries([session], section: section, groups: state.groups)
            list += workspaceEntries([session], section: section, state: state)
            if state.setMembers.contains(where: { $0.contains(session.id) }) {
                list.append(PaletteEntry(section: section, title: "Move out of set", action: .moveOut(sessionID: session.id)))
            }
            // A host's folder isn't on this Mac.
            if session.can(.openInEditor) {
                list.append(PaletteEntry(
                    section: section, title: "Open in editor", shortcut: keys.label(.openInEditor), action: .openInEditor(session)))
            }
            if session.can(.diff) {
                list.append(PaletteEntry(section: section, title: "View changes", shortcut: keys.label(.changes), action: .changes(session)))
            }
            list.append(PaletteEntry(section: section, title: "Copy folder path", action: .copy(session.cwd)))
            list.append(PaletteEntry(section: section, title: "Copy session ID", action: .copy(session.id)))
            // Its agent's conversation id, once a hook has given it.
            if let agent = session.runningAgent, !session.claudeSessionID.isEmpty {
                let what = agent == .claude ? "Claude session ID" : "\(agent.title) conversation ID"
                list.append(PaletteEntry(section: section, title: "Copy \(what)", action: .copy(session.claudeSessionID)))
            }
            if !session.transcriptPath.isEmpty {
                list.append(PaletteEntry(section: section, title: "Copy transcript path", action: .copy(session.transcriptPath)))
            }
            if session.harnessKind != "terminal" {
                list.append(PaletteEntry(section: section, title: "Take over from…", action: .takeOverInto(session)))
            }
        }
        list += groupCommands(state)
        list += workspaceCommands(state)
        if state.needsYou {
            list.append(PaletteEntry(section: "Go to", title: "Next needing attention", shortcut: keys.label(.nextAttention), action: .nextAttention))
        }
        for session in state.sessions where session.id != current?.id {
            list.append(PaletteEntry(
                section: "Go to", title: session.displayName, shortcut: session.status, key: session.id, session: session,
                action: .select(sessionID: session.id)))
        }
        for agent in Harness.agents {
            list.append(PaletteEntry(
                section: "New", title: "\(agent.title) session",
                shortcut: agent == state.defaultHarness ? keys.label(.newClaude) : "",
                action: .newSession(harness: agent.id)))
        }
        list.append(PaletteEntry(section: "New", title: "Terminal", shortcut: keys.label(.newTerminal), action: .newSession(harness: Harness.terminal.id)))
        list.append(PaletteEntry(section: "New", title: "New session…", shortcut: keys.label(.newSession), action: .chooseHarness))
        list.append(PaletteEntry(section: "New", title: "Resume a session…", shortcut: keys.label(.resume), action: .resume))
        list.append(PaletteEntry(section: "New", title: "Take over from a session…", shortcut: keys.label(.takeOver), action: .takeOver))
        list.append(PaletteEntry(section: "New", title: "Group…", action: .newGroup([])))
        list.append(PaletteEntry(section: "New", title: "Folder…", action: .newFolder([])))
        list.append(PaletteEntry(section: "New", title: state.markedCount > 1 ? "Fan out \(state.markedCount) marked sessions…" : "Fan-out…",
                                 shortcut: keys.label(.newFanOut), action: .newFanOut))
        for host in state.hosts {
            list.append(PaletteEntry(section: "New", title: "Session on \(host)…", key: host, action: .newOnHost(host)))
        }
        for (title, action, direction, kind) in [
            ("Split right", KeyAction.splitRight, SplitDirection.right, SplitKind.terminal),
            ("Split down", .splitDown, .down, .terminal),
            ("Split right with agent", .splitRightAgent, .right, .agent),
            ("Split down with agent", .splitDownAgent, .down, .agent),
            ("Split right…", .splitRightAsk, .right, .ask),
            ("Split down…", .splitDownAsk, .down, .ask),
        ] {
            list.append(PaletteEntry(section: "Panes", title: title, shortcut: keys.label(action), action: .split(direction, kind)))
        }
        list.append(PaletteEntry(section: "Panes", title: "Close pane", shortcut: keys.label(.closePane), action: .closePane))
        if state.paneCount > 1 {
            for (title, shortcut, direction) in [
                ("Focus left", keys.label(.focusLeft), FocusDirection.left), ("Focus down", keys.label(.focusDown), .down),
                ("Focus up", keys.label(.focusUp), .up), ("Focus right", keys.label(.focusRight), .right),
            ] {
                list.append(PaletteEntry(section: "Panes", title: title, shortcut: shortcut, action: .focus(direction)))
            }
            list.append(PaletteEntry(section: "Panes", title: "Equalize panes", shortcut: keys.label(.equalize), action: .equalizePanes))
        }
        if state.sideBySide {
            list.append(PaletteEntry(section: "Panes", title: "Leave side by side", shortcut: keys.label(.sideBySide), action: .sideBySide))
        } else if state.sideBySideCount > 1 {
            list.append(PaletteEntry(section: "Panes", title: "Side by side (\(state.sideBySideCount) sessions)", shortcut: keys.label(.sideBySide),
                                     action: .sideBySide))
        }
        if state.showsScreen {
            for command in screenCommands {
                list.append(PaletteEntry(
                    section: "Screen", title: command.title, shortcut: command.shortcut, action: .screen(binding: command.binding)))
            }
        }
        list.append(PaletteEntry(section: "App", title: "Inbox", shortcut: keys.label(.inbox), action: .inbox))
        list.append(PaletteEntry(section: "App", title: "Scheduled jobs", shortcut: keys.label(.scheduled), action: .scheduled))
        list.append(PaletteEntry(section: "App", title: state.speechOn ? "Turn speech off" : "Turn speech on", action: .toggleSpeech))
        if state.speechOn, current?.runningAgent != nil || state.speaking {
            let title = state.speaking ? "Stop reading" : "Read the latest message aloud"
            list.append(PaletteEntry(section: "App", title: title, shortcut: keys.label(.readAloud), action: .toggleReading))
        }
        list.append(PaletteEntry(
            section: "Sessions", title: AgentRemoteControlSetting.paletteTitle(isOn: state.agentRemoteControl), action: .toggleAgentRemoteControl))
        list.append(PaletteEntry(
            section: "Remote", title: RemoteSettingsModel.paletteTitle(hostingOn: state.hostingOn), action: .toggleHosting))
        list.append(PaletteEntry(section: "Remote", title: "Remote hosts…", action: .remoteHosts))
        list.append(PaletteEntry(section: "Remote", title: "Remote settings…", action: .remoteSettings))
        list.append(PaletteEntry(
            section: "App", title: state.popupReads ? "Stop reading aloud in the popup" : "Read aloud in the popup",
            action: .togglePopupReading))
        list.append(PaletteEntry(
            section: "App", title: state.popupOn ? "Turn popup off" : "Turn popup on", shortcut: keys.label(.togglePopup), action: .togglePopup))
        for style in ReplyPopupStyle.allCases where style != state.popupStyle {
            list.append(PaletteEntry(section: "App", title: "Popup style: \(style.label)", action: .popupStyle(style)))
        }
        for opens in PopupOpens.allCases where opens != state.popupOpens {
            list.append(PaletteEntry(section: "App", title: "Popup opens for: \(opens.label)", action: .popupOpens(opens)))
        }
        if let current {
            list.append(PaletteEntry(section: "App", title: "Inbox for \(current.displayName)", action: .inboxFor(current)))
        }
        list.append(PaletteEntry(section: "App", title: "Change theme…", shortcut: keys.label(.themes), action: .themes))
        list.append(PaletteEntry(section: "App", title: "Settings…", shortcut: keys.label(.settings), action: .settings))
        list.append(PaletteEntry(section: "App", title: "Keyboard shortcuts…", shortcut: keys.label(.shortcuts), action: .shortcuts))
        list.append(PaletteEntry(section: "App", title: "Focus sidebar", shortcut: keys.label(.focusSidebar), action: .focusSidebar))
        list.append(PaletteEntry(section: "App", title: "Collapse or expand sidebar", shortcut: keys.label(.toggleSidebar), action: .toggleSidebar))
        list.append(PaletteEntry(section: "App", title: "Release notes", action: .releaseNotes))
        list.append(PaletteEntry(section: "App", title: "Report a bug…", action: .report(.bug)))
        list.append(PaletteEntry(section: "App", title: "Request a feature…", action: .report(.feature)))
        list.append(PaletteEntry(section: "App", title: "Quit", shortcut: keys.label(.quit), action: .quit))
        return list
    }

    /// Focusing the group, leaving focus, and archiving the group.
    static func groupCommands(_ state: PaletteState) -> [PaletteEntry] {
        var list: [PaletteEntry] = []
        if let focused = state.focusedGroup {
            list.append(PaletteEntry(section: "Groups", title: "Leave focus on \(focused.title)", action: .focusGroup(nil)))
        }
        guard let group = state.group else { return list }
        if group.key != state.focusedGroup?.key {
            list.append(PaletteEntry(section: "Groups", title: "Focus \(group.title)", key: group.key, action: .focusGroup(group.key)))
        }
        if group.isFolder {
            list.append(PaletteEntry(section: "Groups", title: "Change the path of \(group.title)…", key: group.key, action: .chooseGroupPath(group.key)))
            list.append(PaletteEntry(section: "Groups", title: "Make \(group.title) a group", key: group.key, action: .clearGroupPath(group.key)))
        } else {
            list.append(PaletteEntry(section: "Groups", title: "Make \(group.title) a folder…", key: group.key, action: .chooseGroupPath(group.key)))
        }
        for parent in SidebarLayout.parents(for: group, in: state.groups) {
            list.append(PaletteEntry(section: "Groups", title: "Move \(group.title) into \(parent.title)", key: group.key + "\u{1F}" + parent.key,
                                     action: .nestGroup(group.key, into: parent.key)))
        }
        if !group.parent.isEmpty {
            list.append(PaletteEntry(section: "Groups", title: "Move \(group.title) to the top level", key: group.key, action: .nestGroup(group.key, into: nil)))
        }
        switch state.muted.reason(group: group, groups: state.groups) {
        case .itself:
            list.append(PaletteEntry(section: "Groups", title: "Unmute \(group.title)", key: group.key, action: .setGroupMuted(group.key, false)))
        case nil:
            list.append(PaletteEntry(section: "Groups", title: "Mute \(group.title)", key: group.key, action: .setGroupMuted(group.key, true)))
        case .group:
            break // its parent mutes it
        }
        for space in SidebarLayout.workspaces(for: group, in: state.workspaces) {
            list.append(PaletteEntry(section: "Groups", title: "Move \(group.title) to workspace \(space.title)", key: group.key + "\u{1F}" + space.key,
                                     action: .moveGroupToWorkspace(group.key, workspace: space.key)))
        }
        list.append(PaletteEntry(section: "Groups", title: "Archive group \(group.title)…", key: group.key, action: .archiveGroup(group.key)))
        return list
    }

    /// Moving sessions to each workspace's No group on their host, but the one
    /// they're all in already. None when one is a scheduled job's run.
    static func workspaceEntries(_ sessions: [Session], section: String, state: PaletteState) -> [PaletteEntry] {
        guard let first = sessions.first, Set(sessions.map(\.hostName)).count == 1,
              !sessions.contains(where: { SidebarLayout.inScheduleGroup($0, groups: state.groups) }) else { return [] }
        let here = SidebarLayout.orderedWorkspaces(state.workspaces).filter { $0.host == first.hostName }
        guard here.count > 1 else { return [] }
        return here.filter { space in !sessions.allSatisfy { $0.workspaceKey == space.key && $0.groupKey == nil } }.map { space in
            PaletteEntry(section: section, title: "Move to workspace \(space.title)", key: space.key,
                         action: .moveToWorkspace(sessions, workspace: space.key))
        }
    }

    /// Showing one workspace or all of them, a new one, and for the one shown,
    /// its links, Edit and Archive.
    static func workspaceCommands(_ state: PaletteState) -> [PaletteEntry] {
        var list: [PaletteEntry] = []
        let live = SidebarLayout.orderedWorkspaces(state.workspaces)
        if state.shownWorkspace != nil {
            list.append(PaletteEntry(section: "Workspaces", title: "Show all workspaces", action: .showWorkspace(nil)))
        }
        for space in live where space.key != state.shownWorkspace?.key {
            list.append(PaletteEntry(section: "Workspaces", title: "Show \(space.title)", key: space.key, action: .showWorkspace(space.key)))
        }
        list.append(PaletteEntry(section: "Workspaces", title: "New workspace…", action: .newWorkspace))
        if let shown = state.shownWorkspace {
            for link in shown.links {
                list.append(PaletteEntry(section: "Workspaces", title: "Open \(link.title)", key: link.url, action: .openLink(link)))
            }
            if shown.host.isEmpty {
                list.append(PaletteEntry(section: "Workspaces", title: "Edit \(shown.title)…", key: shown.key, action: .editWorkspace(shown.key)))
            }
            if !shown.isDefault {
                list.append(PaletteEntry(section: "Workspaces", title: "Archive workspace \(shown.title)…", key: shown.key,
                                         action: .archiveWorkspace(shown.key)))
            }
        }
        return list
    }

    /// The question and note of the alert that confirms archiving a group with these sessions in it.
    static func groupArchivePrompt(_ group: SessionGroup, sessions: [Session]) -> (title: String, note: String) {
        let count = sessions.count == 1 ? "its 1 session" : "its \(sessions.count) sessions"
        let title = sessions.isEmpty ? "Archive \(group.title)?" : "Archive \(group.title) and \(count)?"
        var notes: [String] = []
        let running = sessions.filter { !["paused", "finished"].contains($0.status) }.count
        if running > 0 { notes.append(running == 1 ? "1 running session will be stopped." : "\(running) running sessions will be stopped.") }
        if sessions.contains(where: \.isTerminal) {
            notes.append("Terminals end, along with everything running in them, and can't be brought back.")
        }
        if sessions.contains(where: { !$0.isTerminal }) {
            notes.append("Agents' conversations are kept: you can unarchive the group and its sessions later.")
        }
        if !group.host.isEmpty { notes.append("It's archived on \(group.host), its host.") }
        return (title, notes.joined(separator: " "))
    }

    /// The question and note of the alert that confirms deleting a group: its
    /// sessions are archived, so to keep one, move it out first.
    static func groupDeletePrompt(_ group: SessionGroup, sessions: [Session]) -> (title: String, note: String) {
        let archive = groupArchivePrompt(group, sessions: sessions)
        guard !sessions.isEmpty else { return ("Delete \(group.title)?", "It has no sessions.") }
        let count = sessions.count == 1 ? "its 1 session" : "its \(sessions.count) sessions"
        return ("Delete \(group.title), and archive \(count)?",
                "To keep a session, move it out first. " + archive.note)
    }

    /// The question and note of the alert that confirms moving sessions out of
    /// a fan-out: they leave it for good, and only running its prompt again
    /// adds a session to it.
    static func leaveFanOutPrompt(_ sessions: [Session], _ fanOut: SessionGroup) -> (title: String, note: String) {
        let what = sessions.count == 1 ? sessions[0].displayName : "\(sessions.count) sessions"
        return ("Move \(what) out of the fan-out \(fanOut.title)?",
                "\(sessions.count == 1 ? "It leaves" : "They leave") the fan-out for good: \(sessions.count == 1 ? "it" : "they") can't be moved back in. "
                    + "Fan Out to Another Harness… adds new sessions to it.")
    }

    /// The question and note of the alert that confirms archiving a workspace:
    /// its groups and sessions go too.
    static func workspaceArchivePrompt(_ workspace: Workspace, groups: Int, sessions: [Session]) -> (title: String, note: String) {
        func count(_ n: Int, _ one: String) -> String { n == 1 ? "its 1 \(one)" : "its \(n) \(one)s" }
        let what = [groups > 0 ? count(groups, "group") : nil, sessions.isEmpty ? nil : count(sessions.count, "session")].compactMap { $0 }
        let title = what.isEmpty ? "Archive \(workspace.title)?" : "Archive \(workspace.title) and \(what.joined(separator: " and "))?"
        var notes: [String] = []
        let running = sessions.filter { !["paused", "finished"].contains($0.status) }.count
        if running > 0 { notes.append(running == 1 ? "1 running session will be stopped." : "\(running) running sessions will be stopped.") }
        if sessions.contains(where: \.isTerminal) {
            notes.append("Terminals end, along with everything running in them, and can't be brought back.")
        }
        notes.append("You can unarchive the workspace, with its groups and sessions, from the Archived section.")
        if !workspace.host.isEmpty { notes.append("It's archived on \(workspace.host), its host.") }
        return (title, notes.joined(separator: " "))
    }

    /// The question and note of the alert that confirms deleting an archived
    /// session for good.
    static func purgePrompt(_ session: Session) -> (title: String, note: String) {
        var note = session.isTerminal ? "This can't be undone."
            : "This can't be undone. The agent's conversation is kept, so you can still resume it from Resume session."
        if !session.worktree.isEmpty {
            note += " Its worktree is removed too, unless it has changes; its branch is kept."
        }
        return ("Delete \(session.displayName) for good?", note)
    }

    /// The question and note of the alert that confirms Clear Archive.
    static func clearArchivePrompt(sessions: Int, groups: Int, workspaces: Int = 0) -> (title: String, note: String) {
        func count(_ n: Int, _ one: String) -> String { n == 1 ? "1 \(one)" : "\(n) \(one)s" }
        let parts = [sessions > 0 ? count(sessions, "archived session") : nil, groups > 0 ? count(groups, "empty archived group") : nil,
                     workspaces > 0 ? count(workspaces, "archived workspace") : nil].compactMap { $0 }
        let what = parts.count > 2 ? parts.dropLast().joined(separator: ", ") + " and " + parts.last! : parts.joined(separator: " and ")
        return ("Delete \(what) for good?",
                "This can't be undone. Agents' conversations are kept, so you can still resume them from Resume session. " +
                "acmd also clears what's been archived longer than archive.clear_after, 14 days unless you change it.")
    }

    /// Remote on or off for the targets on this Mac (on, unless all are already),
    /// and Remove for those added from a host, live or gone from there.
    static func remoteEntries(_ targets: [Session], section: String, keys: Keymap = .shared) -> [PaletteEntry] {
        var list: [PaletteEntry] = []
        let local = targets.filter { !$0.isOnHost }
        if !local.isEmpty {
            let on = local.contains { !$0.isRemote }
            list.append(PaletteEntry(section: section, title: on ? "Turn Remote on" : "Turn Remote off", action: .setRemote(local, on)))
        }
        return list
    }

    /// The question and note of the alert that confirms archiving these sessions.
    static func archivePrompt(_ sessions: [Session]) -> (title: String, note: String)? {
        guard let first = sessions.first else { return nil }
        let title = sessions.count == 1 ? "Archive \(first.displayName)?" : "Archive \(sessions.count) sessions?"
        var notes: [String] = []
        if sessions.contains(where: \.isTerminal) {
            notes.append("Terminals end, along with everything running in them, and can't be brought back.")
        }
        if sessions.contains(where: { !$0.isTerminal }) {
            notes.append("Agents stop. You can unarchive them later and continue the conversation.")
        }
        // A host's session is archived on its host: it's the host's.
        let onHosts = sessions.filter(\.isOnHost)
        if onHosts.count == 1, let one = onHosts.first {
            let name = sessions.count == 1 ? "It" : one.displayName
            notes.append("\(name) is archived on \(one.hostName), its host.")
        } else if onHosts.count > 1 {
            notes.append("Sessions on a host are archived there.")
        }
        return (title, notes.joined(separator: " "))
    }
}
