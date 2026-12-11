import SwiftUI

/// The session list, drawn like part of a terminal program.
struct SidebarView: View {
    @Bindable var store: SessionStore
    /// Takes the keyboard for the sidebar.
    let keys: SidebarKeyView
    let showCommands: () -> Void
    /// Collapses the sidebar to its strip, or expands it.
    let toggle: () -> Void
    /// Shows the next session one of the strip's icons counts.
    let showNext: (SidebarStrip.Kind) -> Void
    let archive: (Session) -> Void
    let rename: (Session) -> Void
    let openInbox: (Session) -> Void
    let openInEditor: (Session) -> Void
    /// Shows the session with its changes beside it.
    let openChanges: (Session) -> Void
    /// Opens the session's transcript in its own window.
    let openTranscript: (Session) -> Void
    /// Opens a sub-agent's transcript in its own window.
    let openSubagent: (Session, Subagent) -> Void
    let moveOut: (Session) -> Void
    let openSet: (Session) -> Void
    /// A click switches to the session, without resuming one that has stopped.
    let clickRow: (Session) -> Void
    /// A double click, like return, shows the session, and resumes one that has stopped.
    let openRow: (Session) -> Void
    /// Turns Remote on or off for a session on this Mac.
    var setRemote: (Session, Bool) -> Void = { _, _ in }
    /// Removes a session added from a host, here only.
    /// Asks for a new group's name, then moves these sessions into it.
    var newGroup: ([Session]) -> Void = { _ in }
    /// Asks for a group's new name.
    var renameGroup: (SessionGroup) -> Void = { _ in }
    /// Asks for a folder's path and name, then makes it with these sessions in it.
    var newFolder: ([Session]) -> Void = { _ in }
    /// Asks for a path, and makes a group a folder there, or changes a folder's.
    var chooseGroupPath: (SessionGroup) -> Void = { _ in }
    var editGroupSetup: (SessionGroup) -> Void = { _ in }
    /// A click on a header: the sidebar takes the keyboard, with the group selected.
    var clickGroup: (SessionGroup) -> Void = { _ in }
    /// Asks, then archives a group and its sessions.
    var archiveGroup: (SessionGroup) -> Void = { _ in }
    /// Asks, then deletes a group and archives its sessions.
    var deleteGroup: (SessionGroup) -> Void = { _ in }
    /// Asks, then deletes an archived session for good.
    var purge: (Session) -> Void = { _ in }
    /// Asks, then deletes everything archived on this Mac for good.
    var clearArchive: () -> Void = {}
    /// Asks for a new workspace's name, description, path and links, on this Mac.
    var newWorkspace: () -> Void = {}
    /// Opens the New Fan-out form.
    var newFanOut: () -> Void = {}
    /// Opens the form that runs a fan-out's prompt in more harnesses.
    var fanOutAgain: (SessionGroup) -> Void = { _ in }
    /// Shows a fan-out's prompt.
    var showFanOutPrompt: (SessionGroup) -> Void = { _ in }
    /// Shows a fan-out's sessions side by side.
    var sideBySide: (SessionGroup) -> Void = { _ in }
    /// Goes back from side by side to the panes that were showing.
    var leaveSideBySide: () -> Void = {}
    /// Opens the form that fans out the marked sessions.
    var fanOutMarked: () -> Void = {}
    /// Asks which session this one takes over from.
    var takeOverInto: (Session) -> Void = { _ in }
    /// Asks for a workspace's new name, description, path and links.
    var editWorkspace: (Workspace) -> Void = { _ in }
    /// Asks, then archives a workspace, its groups and its sessions.
    var archiveWorkspace: (Workspace) -> Void = { _ in }
    /// Asks for a new workspace, and unarchives an archived session into it.
    var unarchiveIntoNewWorkspace: (Session) -> Void = { _ in }
    /// Asks for a new workspace, and unarchives an archived group into it.
    var unarchiveGroupIntoNewWorkspace: (SessionGroup) -> Void = { _ in }
    @State private var showArchived = false
    /// The sessions whose sub-agents are listed, by host/id. Closed by
    /// default, and not kept: it's only how the sidebar looks.
    @State private var openSubagents: Set<String> = []

    private var theme: AppTheme { .shared }

    /// Group headers and the sessions the filter lists, with each set's together.
    private var rows: [SidebarRow] { store.sidebarRows }

    /// Groups or a list, and the sort: this app's own view.
    private var viewMenu: some View {
        Menu {
            Picker("Show", selection: $store.options.mode) {
                ForEach(SidebarOptions.Mode.allCases, id: \.self) { Text($0.title).tag($0) }
            }
            .pickerStyle(.inline)
            Picker("Sort by", selection: $store.options.sort) {
                ForEach(SidebarOptions.Sort.allCases, id: \.self) { Text($0.title).tag($0) }
            }
            .pickerStyle(.inline)
            Toggle("Descending", isOn: $store.options.descending)
            Divider()
            Button("New Group…") { newGroup([]) }
            Button("New Folder…") { newFolder([]) }
            Button("New Fan-out…") { newFanOut() }
            Button("New Workspace…") { newWorkspace() }
        } label: {
            Text(store.options.mode == .groups ? "groups ▾" : "list ▾").font(AppFont.ui(11)).foregroundStyle(theme.dim)
        }
        .menuStyle(.borderlessButton)
        .menuIndicator(.hidden)
        .fixedSize()
        .help("Show groups or one list, and how sessions are sorted")
    }

    /// Takes sessions or a group dropped on a group.
    private func drop(_ items: [String], onto group: String) -> Bool {
        let locked = Set(store.sessions.filter { SidebarLayout.inScheduleGroup($0, groups: store.groups) }.map(\.id))
        guard let action = SidebarDrop.action(items: items, onto: group, groups: store.groups, marked: store.markedIDs, locked: locked,
                                              workspaces: store.workspaces) else {
            return false
        }
        store.perform(action)
        return true
    }

    /// From the daemon's snapshot: it changes as clients attach.
    private var attached: [String: Int] { store.remote?.attached ?? [:] }

    /// All, Local, Remote or a host: only once there's a host to tell apart.
    @ViewBuilder private var filterMenu: some View {
        let hosts = store.filterHosts
        if !hosts.isEmpty {
            Menu {
                ForEach(SidebarFilter.choices(hosts: hosts)) { choice in
                    Button {
                        store.filter = choice
                    } label: {
                        if choice == store.shownFilter { Label(choice.title, systemImage: "checkmark") } else { Text(choice.title) }
                    }
                }
            } label: {
                Text(store.shownFilter.title.lowercased() + " ▾").font(AppFont.ui(11)).foregroundStyle(theme.dim)
            }
            .menuStyle(.borderlessButton)
            .menuIndicator(.hidden)
            .fixedSize()
            .help("Which sessions to list: all, this Mac's, or a Remote host's")
        }
    }

    /// The number keys 1 to 9, by session.
    /// The keys the sidebar answers while it has the keyboard.
    private var sidebarHint: String {
        let keys = Keymap.shared
        return ["1-9", keys.label(.nextNeedingYou), keys.label(.mark), keys.label(.open), keys.label(.back), keys.label(.shortcuts)]
            .filter { !$0.isEmpty }.joined(separator: " ")
    }

    private var numbers: [String: Int] {
        Dictionary(uniqueKeysWithValues: store.sidebarIDs.prefix(9).enumerated().map { ($1, $0 + 1) })
    }

    var body: some View {
        Group {
            if store.sidebarSize.collapsed {
                SidebarStripView(store: store, expand: toggle, showNext: showNext)
            } else {
                list
            }
        }
        .font(AppFont.ui(13))
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(theme.bg)
        .background(SidebarKeyHost(view: keys))
    }

    private var list: some View {
        VStack(alignment: .leading, spacing: 0) {
            ScrollViewReader { scroll in
            ScrollView {
                VStack(alignment: .leading, spacing: 0) {
                    workspacePicker
                    HStack {
                        heading("Sessions")
                        filterMenu.padding(.bottom, 2)
                        viewMenu.padding(.bottom, 2)
                        Spacer(minLength: 0)
                        if store.sidebarFocused {
                            Text(sidebarHint)
                                .font(AppFont.ui(11))
                                .foregroundStyle(theme.dim)
                                .padding(.horizontal, 12)
                                .lineLimit(1)
                                .truncationMode(.tail)
                                .layoutPriority(-1)
                        }
                    }
                    if rows.isEmpty {
                        Text(emptyText).foregroundStyle(theme.dim).padding(.horizontal, 12)
                    }
                    ForEach(rows) { sidebarRow in
                        switch sidebarRow {
                        case .workspace(let header):
                            workspaceHeader(header)
                        case .header(let header):
                            groupHeader(header)
                        case .noGroup(let header):
                            noGroupLine(header)
                        case .session(let session, let link, let depth, let children):
                            sessionRow(session, link: link, depth: depth, children: children)
                        }
                    }
                    if store.shownWorkspace == nil ? !store.archivedBlocks.isEmpty : !store.archivedSections.isEmpty {
                        archivedSection
                    }
                }
                .padding(.top, 4)
            }
            .onChange(of: store.cursorID) {
                if let id = store.cursorID, store.sidebarFocused { scroll.scrollTo(id) }
            }
            }
            Spacer(minLength: 0)
            footer
        }
    }

    /// A group's header: click to select the group, or its arrow to collapse it;
    /// drop sessions on it to move them in, or another group to put that one here.
    private func groupHeader(_ header: GroupHeader) -> some View {
        let group = header.group
        let headerID = SidebarLayout.headerID(group.key)
        return GroupHeaderRow(header: header, isSelected: store.selectedGroupKey == group.key,
                              isCursor: store.sidebarFocused && store.cursorID == headerID,
                              isMarked: store.markedIDs.contains(headerID),
                              isFocused: store.options.focused == group.key,
                              muted: store.muteReason(group),
                              toggle: { store.toggleCollapsed(group.key) })
            .id(headerID)
            .contentShape(Rectangle())
            .onTapGesture { clickGroup(group) }
            .draggable(SidebarDrop.groupItem(group.key))
            .dropDestination(for: String.self) { items, _ in drop(items, onto: group.key) }
            .contextMenu {
                Button(header.collapsed ? "Expand" : "Collapse") { store.toggleCollapsed(group.key) }
                if store.options.focused == group.key {
                    Button("Leave Focus") { store.focusGroup(nil) }
                } else {
                    Button("Focus") { store.focusGroup(group.key) }
                }
                groupMuteButton(group)
                if group.isFanOut {
                    // Only this Mac's: the form starts sessions here.
                    if group.host.isEmpty { Button("Fan Out to Another Harness…") { fanOutAgain(group) } }
                    Button("Show Prompt…") { showFanOutPrompt(group) }
                    sideBySideButton(group)
                    Divider()
                }
                // A schedule group's name is its job's, and its runs start in
                // the job's folder: the job says both.
                if !group.isSchedule { Button("Rename…") { renameGroup(group) } }
                if group.isFolder {
                    Button("Change Path…") { chooseGroupPath(group) }
                    Button("Worktree Setup Command…") { editGroupSetup(group) }
                    Button("Make Group") { store.setGroupPath(group.key, nil) }
                } else if !group.isSchedule && !group.isFanOut {
                    Button("Make Folder…") { chooseGroupPath(group) }
                }
                Menu("Colour") {
                    Section("Theme") {
                        ForEach(GroupColor.themeNames, id: \.self) { colorButton(group, $0) }
                    }
                    Section("Fixed") {
                        ForEach(GroupColor.fixed.map { "fixed-" + $0.name }, id: \.self) { colorButton(group, $0) }
                    }
                    Divider()
                    Button("Custom…") {
                        let start = GroupColor.resolve(group.color, isDark: theme.isDark).nsColor(theme: theme)
                        CustomGroupColor.shared.open(start: start) { store.setGroupColor(group.key, $0) }
                    }
                }
                Button("Move Up") { store.moveGroup(group.key, by: -1) }
                Button("Move Down") { store.moveGroup(group.key, by: 1) }
                let parents = SidebarLayout.parents(for: group, in: store.groups)
                if !parents.isEmpty {
                    Menu("Move Into") {
                        ForEach(parents) { parent in
                            Button { store.nestGroup(group.key, into: parent.key) } label: { Label(parent.title, systemImage: parent.symbol) }
                        }
                    }
                }
                if !group.parent.isEmpty {
                    Button("Move to Top Level") { store.nestGroup(group.key, into: nil) }
                }
                let spaces = SidebarLayout.workspaces(for: group, in: store.workspaces)
                if !spaces.isEmpty {
                    Menu("Move to Workspace") {
                        ForEach(spaces) { space in
                            Button { store.moveGroup(group.key, toWorkspace: space.key) } label: { Label(space.title, systemImage: space.symbol) }
                        }
                    }
                }
                Divider()
                Button("Archive Group…") { archiveGroup(group) }
                if !group.isSchedule { Button("Delete Group…") { deleteGroup(group) } }
            }
    }

    /// The quiet line over a host's sessions in no group. It isn't a group: no
    /// menu, colour or collapse. Sessions dropped on it leave their group.
    private func noGroupLine(_ header: NoGroupHeader) -> some View {
        HStack(spacing: 6) {
            Text(header.title).foregroundStyle(theme.dim).lineLimit(1)
            Spacer(minLength: 0)
            Text("\(header.count)").foregroundStyle(theme.dim)
        }
        .font(AppFont.ui(12))
        .padding(.leading, 12 + CGFloat(header.depth) * GroupHeaderRow.level)
        .padding(.trailing, 12)
        .padding(.top, 10)
        .padding(.bottom, 2)
        .contentShape(Rectangle())
        .dropDestination(for: String.self) { items, _ in drop(items, onto: header.dropKey) }
    }

    /// The groups a session can move to, and a new one.
    /// A Colour menu item: the colour's dot and name, ticked if it's the group's.
    private func colorButton(_ group: SessionGroup, _ color: String) -> some View {
        Button { store.setGroupColor(group.key, color) } label: {
            Label { Text((group.color == color ? "✓ " : "") + GroupColor.label(color)) } icon: {
                Image(nsImage: GroupColor.swatch(color, theme: theme))
            }
        }
    }

    @ViewBuilder private func moveToGroupMenu(_ session: Session) -> some View {
        Menu("Move to Group") {
            ForEach(SidebarLayout.groups(for: session, in: store.groups)) { group in
                if group.key != session.groupKey {
                    Button {
                        store.moveSessions(store.actionTargets(forRow: session).map(\.id), to: group.key)
                    } label: {
                        Label(group.title, systemImage: group.symbol)
                    }
                }
            }
            Divider()
            Button("New Group…") { newGroup(store.actionTargets(forRow: session)) }
            Button("New Folder…") { newFolder(store.actionTargets(forRow: session)) }
            if session.groupKey != nil {
                Button("No Group") { store.moveToNoGroup(store.actionTargets(forRow: session).map(\.id)) }
            }
        }
        let spaces = SidebarLayout.workspaces(for: session, in: store.workspaces, groups: store.groups)
        if !spaces.isEmpty {
            Menu("Move to Workspace") {
                ForEach(spaces) { space in
                    Button {
                        store.moveSessions(store.actionTargets(forRow: session).map(\.id), toWorkspace: space.key)
                    } label: {
                        Label(space.title, systemImage: space.symbol)
                    }
                }
            }
        }
    }

    /// What the sidebar says when it lists nothing.
    private var emptyText: String {
        if let shown = store.shownWorkspace {
            let all = store.sessions.count
            return all == 0 ? "none" : "none in \(shown.title): \(all) in all workspaces"
        }
        return store.sessions.isEmpty ? "none" : "none here: \(store.sessions.count) in All"
    }

    /// The workspace shown, and the menu that picks another: all of them, or
    /// one, this Mac's first, then each host's.
    private var workspacePicker: some View {
        let shown = store.shownWorkspace
        let spaces = SidebarLayout.orderedWorkspaces(store.workspaces)
        let hosts = Array(Set(spaces.map(\.host))).sorted { a, b in a.isEmpty || (!b.isEmpty && a < b) }
        return HStack(spacing: 6) {
            Menu {
                Button { store.showWorkspace(nil) } label: { pickerLabel("All Workspaces", ticked: shown == nil, symbol: nil) }
                ForEach(hosts, id: \.self) { host in
                    Section(host.isEmpty ? "This Mac" : host) {
                        ForEach(spaces.filter { $0.host == host }) { space in
                            Button { store.showWorkspace(space.key) } label: {
                                pickerLabel(space.title, ticked: shown?.key == space.key, symbol: space.symbol)
                            }
                        }
                    }
                }
                Divider()
                Button("New Workspace…") { newWorkspace() }
                if let shown {
                    workspaceItems(shown, inPicker: true)
                }
            } label: {
                Text((shown?.title ?? "All workspaces") + " ▾").fontWeight(.bold).foregroundStyle(theme.cyan).lineLimit(1)
            }
            .menuStyle(.borderlessButton)
            .menuIndicator(.hidden)
            .fixedSize()
            .help("Show one workspace, or all of them")
            .accessibilityLabel("Workspace: " + (shown?.title ?? "All workspaces"))
            Spacer(minLength: 0)
            if let path = shown?.shownPath {
                Text(path).font(AppFont.ui(11)).foregroundStyle(theme.dim).lineLimit(1).truncationMode(.head)
                    .help(shown?.path ?? "")
            }
            SidebarToggle(collapsed: false, toggle: toggle)
        }
        .padding(.leading, 12)
        .padding(.trailing, 8)
        .padding(.bottom, 4)
    }

    private func pickerLabel(_ title: String, ticked: Bool, symbol: String?) -> some View {
        Label { Text((ticked ? "✓ " : "") + title) } icon: { if let symbol { Image(systemName: symbol) } }
    }

    /// What a workspace's menu offers: its links, Edit, and Archive for one
    /// that isn't the default. A host's is edited there.
    @ViewBuilder private func workspaceItems(_ space: Workspace, inPicker: Bool) -> some View {
        if !space.links.isEmpty {
            Menu("Links") {
                ForEach(space.links, id: \.self) { link in
                    Button(link.title) { WorkspaceLinks.open(link) }
                }
            }
        }
        if space.host.isEmpty {
            Button("Edit Workspace…") { editWorkspace(space) }
        }
        if !inPicker {
            Button("Move Up") { store.moveWorkspace(space.key, by: -1) }
            Button("Move Down") { store.moveWorkspace(space.key, by: 1) }
        }
        if !space.isDefault {
            Divider()
            Button("Archive Workspace…") { archiveWorkspace(space) }
        }
    }

    /// A workspace's header in All workspaces: its arrow collapses it, a click
    /// makes it where ⌘N starts, and sessions or a group dropped on it go in it.
    private func workspaceHeader(_ header: WorkspaceHeader) -> some View {
        let space = header.workspace
        return WorkspaceHeaderRow(header: header, isSelected: store.selectedWorkspaceKey == space.key,
                                  toggle: { store.toggleCollapsed(workspace: space.key) })
            .contentShape(Rectangle())
            .onTapGesture { store.selectWorkspace(space.key) }
            .dropDestination(for: String.self) { items, _ in drop(items, onto: header.dropKey) }
            .contextMenu {
                Button(header.collapsed ? "Expand" : "Collapse") { store.toggleCollapsed(workspace: space.key) }
                Button("Show Only This Workspace") { store.showWorkspace(space.key) }
                Divider()
                workspaceItems(space, inPicker: false)
            }
    }

    /// A fan-out's Side by Side, or Leave Side by Side while it shows.
    @ViewBuilder private func sideBySideButton(_ group: SessionGroup) -> some View {
        if store.showsSideBySide {
            Button("Leave Side by Side") { leaveSideBySide() }
        } else {
            Button("Side by Side") { sideBySide(group) }
        }
    }

    /// Mute or Unmute; greyed out when its group mutes it.
    @ViewBuilder private func sessionMuteButton(_ session: Session) -> some View {
        switch store.muteReason(session) {
        case .group: Button("Muted by Group") {}.disabled(true)
        case .itself: Button("Unmute") { store.setMuted(store.actionTargets(forRow: session).map(\.id), false) }
        case nil: Button("Mute") { store.setMuted(store.actionTargets(forRow: session).map(\.id), true) }
        }
    }

    /// The same for a group: one inside a muted group is muted by it.
    @ViewBuilder private func groupMuteButton(_ group: SessionGroup) -> some View {
        switch store.muteReason(group) {
        case .group: Button("Muted by Group") {}.disabled(true)
        case .itself: Button("Unmute") { store.setGroupMuted(group.key, false) }
        case nil: Button("Mute") { store.setGroupMuted(group.key, true) }
        }
    }

    @ViewBuilder private func sessionRow(_ session: Session, link: SetLink, depth: Int, children: SidebarRow.Children = .none) -> some View {
                        let row = (session: session, link: link)
                        let place = store.place(of: session, clients: attached)
                        if row.link == .first {
                            SetLabelRow(depth: depth)
                                .contentShape(Rectangle())
                                .simultaneousGesture(TapGesture().onEnded { clickRow(session) })
                                .simultaneousGesture(TapGesture(count: 2).onEnded { openSet(session) })
                        }
                        SessionRow(
                            session: session,
                            link: row.link == .first ? .middle : row.link,
                            isSelected: store.selectedID == session.id,
                            isVisible: store.visibleIDs.contains(session.id),
                            isClosed: store.closedIDs.contains(session.id),
                            isCursor: store.sidebarFocused && store.cursorID == session.id,
                            isMarked: store.markedIDs.contains(session.id),
                            unread: store.unreadCount(session: session.id),
                            number: store.sidebarFocused ? numbers[session.id] : nil,
                            showsFolder: true,
                            depth: depth,
                            place: place,
                            scheduled: session.scheduledNote(jobs: store.jobs),
                            muted: store.muteReason(session),
                            startedFrom: store.startedFrom(session),
                            children: children,
                            toggleChildren: { store.toggleCollapsed(SidebarLayout.childrenKey(session)) })
                            .id(session.id)
                            .contentShape(Rectangle())
                            // Not simultaneous: a click on the children's arrow is only the arrow's.
                            .onTapGesture { clickRow(session) }
                            .simultaneousGesture(TapGesture(count: 2).onEnded { openRow(session) })
                            .contextMenu {
                                if store.showsSideBySide {
                                    Button("Leave Side by Side") { leaveSideBySide() }
                                    Divider()
                                }
                                if store.markedIDs.count > 1 && store.markedIDs.contains(session.id) {
                                    Button("Fan Out \(store.markedIDs.count) Marked Sessions…") { fanOutMarked() }
                                    Divider()
                                }
                                if row.link != .none {
                                    Button("Move Out of Set") { moveOut(session) }
                                }
                                Button("Inbox") { openInbox(session) }
                                Button("Copy Session ID") { Clipboard.copy(session.id) }
                                if let agent = session.agentID {
                                    Button("Copy \(agent.agent.idMenuTitle)") { Clipboard.copy(agent.id) }
                                }
                                if !session.transcriptPath.isEmpty {
                                    Button("Copy Transcript Path") { Clipboard.copy(session.transcriptPath) }
                                }
                                Button("View Transcript") { openTranscript(session) }
                                    .disabled(!session.can(.transcript))
                                Button("View Changes") { openChanges(session) }
                                    .disabled(!session.can(.diff))
                                if session.harnessKind != "terminal" {
                                    Button("Take Over From…") { takeOverInto(session) }
                                }
                                if !session.isOnHost {
                                    Button("Open in Editor") { openInEditor(session) }
                                }
                                Button("Rename…") { rename(session) }
                                sessionMuteButton(session)
                                if place.canToggleRemote {
                                    Button(session.isRemote ? "Turn Remote Off" : "Turn Remote On") {
                                        setRemote(session, !session.isRemote)
                                    }
                                }
                                if place.canArchive {
                                    Button("Archive…") { archive(session) }
                                }
                                if !SidebarLayout.inScheduleGroup(session, groups: store.groups) { moveToGroupMenu(session) }
                            }
                            .draggable(SidebarDrop.sessionItem(session.id))
                            .dropDestination(for: String.self) { items, _ in
                                drop(items, onto: session.groupKey ?? SidebarLayout.noGroupKey(session.hostName))
                            }
                        if !session.subagents.isEmpty {
                            subagentRows(session, depth: depth)
                        }
    }

    private func subagentRows(_ session: Session, depth: Int) -> some View {
        let key = "\(session.hostName)/\(session.id)"
        return SubagentRows(agents: session.subagents, inset: 24 + CGFloat(depth) * GroupHeaderRow.level, open: Binding(
            get: { openSubagents.contains(key) },
            set: { if $0 { openSubagents.insert(key) } else { openSubagents.remove(key) } }
        )) { openSubagent(session, $0) }
    }

    private var footer: some View {
        VStack(spacing: 0) {
            if let problem = store.problem {
                Text(problem)
                    .font(AppFont.ui(11))
                    .foregroundStyle(theme.red)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 6)
            }
            Rectangle().fill(Color(nsColor: theme.line)).frame(height: 1)
            HStack {
                Text("commands").foregroundStyle(theme.fg)
                Spacer()
                Text(Keymap.shared.label(.commands)).foregroundStyle(theme.dim)
            }
            .padding(.horizontal, 12)
            .padding(.vertical, 7)
            .contentShape(Rectangle())
            .onTapGesture(perform: showCommands)
        }
    }

    private var archivedSection: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 6) {
                Text(showArchived ? "▾" : "▸").foregroundStyle(theme.dim)
                    .frame(width: GroupHeaderRow.arrowWidth, alignment: .leading)
                Text("Archived").fontWeight(.bold).foregroundStyle(theme.magenta)
                Spacer()
                Text("\(store.archivedCount)").foregroundStyle(theme.dim)
            }
            .padding(.horizontal, 12)
            .padding(.top, 16)
            .padding(.bottom, 2)
            .contentShape(Rectangle())
            .onTapGesture { showArchived.toggle() }
            .contextMenu {
                let clear = store.clearable
                Button("Clear Archive…") { clearArchive() }
                    .disabled(clear.sessions.isEmpty && clear.groups.isEmpty && store.clearableWorkspaces.isEmpty)
            }
            if showArchived {
                if store.shownWorkspace != nil {
                    archivedSections(store.archivedSections, depth: 0)
                } else {
                    ForEach(store.archivedBlocks) { block in
                        if let space = block.workspace { archivedWorkspaceLine(space, count: block.sections.reduce(0) { $0 + $1.sessions.count }) }
                        archivedSections(block.sections, depth: block.workspace == nil ? 0 : 1)
                    }
                }
            }
        }
    }

    /// The Archived section's groups and sessions, depth levels in.
    private func archivedSections(_ sections: [ArchivedSection], depth: Int) -> some View {
        ForEach(sections) { section in
            archivedHeader(section, depth: depth)
            ForEach(section.sessions) { session in
                SessionRow(session: session, link: .none, isSelected: false, isVisible: false, isClosed: false,
                    isCursor: false, isMarked: false, unread: 0, showsFolder: true, depth: depth + 1,
                    scheduled: session.scheduledNote(jobs: store.jobs))
                    .contextMenu {
                        Button("View Transcript") { openTranscript(session) }
                            .disabled(!session.can(.transcript))
                        if !session.transcriptPath.isEmpty {
                            Button("Copy Transcript Path") { Clipboard.copy(session.transcriptPath) }
                        }
                        if session.can(.unarchive) {
                            Button("Unarchive") { store.unarchive(session.id) }
                            unarchiveIntoMenu(host: session.hostName, current: session.workspaceKey,
                                              into: { store.unarchive(session.id, into: $0) },
                                              new: { unarchiveIntoNewWorkspace(session) })
                        }
                        if session.can(.purge) {
                            Button("Delete…") { purge(session) }
                        }
                    }
            }
        }
    }

    /// Unarchive Into: another live workspace on host, or a new one.
    @ViewBuilder private func unarchiveIntoMenu(host: String, current: String, into: @escaping (String) -> Void,
                                                new: @escaping () -> Void) -> some View {
        let others = SidebarLayout.orderedWorkspaces(store.workspaces).filter { $0.host == host && $0.key != current }
        Menu("Unarchive Into") {
            ForEach(others) { space in
                Button { into(space.key) } label: { Label(space.title, systemImage: space.symbol) }
            }
            if host.isEmpty {
                if !others.isEmpty { Divider() }
                Button("New Workspace…", action: new)
            }
        }
    }

    /// A workspace's line in the Archived section: what's archived in it is
    /// under it. An archived workspace comes back from its menu.
    private func archivedWorkspaceLine(_ space: Workspace, count: Int) -> some View {
        HStack(spacing: 6) {
            Image(systemName: space.symbol).font(AppFont.ui(11)).foregroundStyle(theme.cyan).frame(width: 12)
            Text(space.title).fontWeight(.bold).foregroundStyle(theme.cyan).lineLimit(1)
            if space.isArchived {
                Text("archived").font(AppFont.ui(11)).foregroundStyle(theme.dim)
            }
            Spacer(minLength: 0)
            Text("\(count)").foregroundStyle(theme.dim)
        }
        .padding(.leading, 12 + GroupHeaderRow.level)
        .padding(.trailing, 12)
        .padding(.top, 8)
        .contentShape(Rectangle())
        .contextMenu {
            if space.isArchived {
                Button("Unarchive Workspace") { store.unarchiveWorkspace(space.key, sessions: false) }
                Button("Unarchive Workspace and Sessions") { store.unarchiveWorkspace(space.key, sessions: true) }
            }
        }
    }

    /// A group in the Archived section: its archived sessions are under it.
    /// An archived group can come back from its menu.
    private func archivedHeader(_ section: ArchivedSection, depth: Int = 0) -> some View {
        let group = section.group
        return HStack(spacing: 6) {
            if let group {
                GroupHeaderRow.icon(group, color: GroupHeaderRow.color(group.color, theme: theme))
                Text(group.title).fontWeight(.bold).foregroundStyle(GroupHeaderRow.color(group.color, theme: theme)).lineLimit(1)
            } else {
                Text(section.title).foregroundStyle(theme.dim).lineLimit(1)
            }
            if group?.isArchived == true {
                Text("archived").font(AppFont.ui(11)).foregroundStyle(theme.dim)
            }
            Spacer(minLength: 0)
            Text("\(section.sessions.count)").foregroundStyle(theme.dim)
        }
        .padding(.leading, 12 + GroupHeaderRow.level * CGFloat(depth + 1)) // under the Archived arrow, as its sessions are
        .padding(.trailing, 12)
        .padding(.top, 6)
        .contentShape(Rectangle())
        .contextMenu {
            if let group, group.isArchived {
                Button("Unarchive Group") { store.unarchiveGroup(group.key, sessions: false) }
                Button("Unarchive Group and Sessions") { store.unarchiveGroup(group.key, sessions: true) }
                unarchiveIntoMenu(host: group.host, current: group.workspaceKey,
                                  into: { store.unarchiveGroup(group.key, sessions: true, into: $0) },
                                  new: { unarchiveGroupIntoNewWorkspace(group) })
            }
        }
    }

    private func heading(_ title: String) -> some View {
        Text(title)
            .fontWeight(.bold)
            .foregroundStyle(theme.magenta)
            .lineLimit(1)
            // Never squeezed: a narrow sidebar truncates the key hint instead.
            .fixedSize(horizontal: true, vertical: false)
            .padding(.horizontal, 12)
            .padding(.bottom, 2)
    }
}

/// A group's line in the sidebar: open or collapsed, its colour and name, how
/// many sessions it lists, and, collapsed, what in it needs you.
/// A muted session's or group's crossed-out bell, saying why on hover.
struct MutedMark: View {
    let reason: MuteList.Reason
    var isSelected = false

    private var theme: AppTheme { .shared }

    var body: some View {
        Image(systemName: "bell.slash")
            .font(AppFont.ui(10))
            .foregroundStyle(isSelected ? theme.bg : theme.dim)
            .help(reason == .itself ? "Muted: no popup or banner" : "Muted by its group: no popup or banner")
            .accessibilityLabel("muted")
    }
}

struct GroupHeaderRow: View {
    let header: GroupHeader
    var isSelected = false
    var isCursor = false
    var isMarked = false
    /// It's the group you focused.
    var isFocused = false
    /// Why it's muted here, if it is.
    var muted: MuteList.Reason? = nil
    /// Collapses or expands it: what its arrow does.
    var toggle: () -> Void = {}

    private var theme: AppTheme { .shared }

    /// Its kind's icon: a folder, a clock for a schedule group, or a dot for
    /// a group, in color.
    static func icon(_ group: SessionGroup, color: Color) -> some View {
        Image(systemName: group.symbol)
            .font(.system(size: group.isFolder || group.isSchedule || group.isFanOut ? 11 : 7))
            .foregroundStyle(color)
            .frame(width: 12)
            .help(group.isFolder ? "Folder: \(group.path)" : (group.isSchedule ? "A scheduled job's runs" : (group.isFanOut ? "Fan-out: one prompt in several harnesses" : "Group")))
    }

    static func color(_ name: String, theme: AppTheme) -> Color { GroupColor.color(name, theme: theme) }

    /// How far in each level is: the arrow and the space after it. So a
    /// session in a group has its icon under the group's icon, and a group
    /// inside another has its arrow there too.
    static let level: CGFloat = 16
    static let arrowWidth: CGFloat = level - 6

    var body: some View {
        VStack(alignment: .leading, spacing: 1) {
            titleLine
            if let path = header.group.shownPath {
                // Lined up with the icon, as a session's folder is: what's
                // before the icon, hidden, holds its place. The end of a long
                // path matters most.
                HStack(spacing: 6) {
                    beforeIcon.hidden()
                    Text(path)
                        .font(AppFont.ui(11))
                        .foregroundStyle(isSelected ? theme.bg : theme.dim)
                        .lineLimit(1)
                        .truncationMode(.head)
                        .help(header.group.path)
                    Spacer(minLength: 0)
                }
            }
        }
        .padding(.leading, 12 + CGFloat(header.depth) * Self.level) // a group inside another, a level in
        .padding(.trailing, 12)
        .padding(.top, 10)
        .padding(.bottom, 2)
        .background(isSelected ? theme.yellow : Color.clear)
        .overlay {
            if isCursor { Rectangle().strokeBorder(isSelected ? theme.bg : theme.fg, lineWidth: 1) }
        }
    }

    /// What's before its icon: the x mark and the arrow.
    @ViewBuilder private var beforeIcon: some View {
        if isMarked {
            Text("x").fontWeight(.bold).foregroundStyle(isSelected ? theme.bg : theme.red)
        }
        Text(header.collapsed ? "▸" : "▾").foregroundStyle(isSelected ? theme.bg : theme.dim)
            .frame(width: Self.arrowWidth, alignment: .leading)
            .contentShape(Rectangle())
            .onTapGesture(perform: toggle)
            .help(header.collapsed ? "Expand" : "Collapse")
    }

    private var titleLine: some View {
        HStack(spacing: 6) {
            beforeIcon
            Self.icon(header.group, color: isSelected ? theme.bg : Self.color(header.group.color, theme: theme))
            Text(header.group.title).fontWeight(.bold)
                .foregroundStyle(isSelected ? theme.bg : Self.color(header.group.color, theme: theme)).lineLimit(1)
            if isFocused {
                Text("focused").font(AppFont.ui(11)).foregroundStyle(isSelected ? theme.bg : theme.dim)
            }
            if let muted {
                MutedMark(reason: muted, isSelected: isSelected)
            }
            Spacer(minLength: 0)
            if header.collapsed, let urgent = header.urgent {
                Text(urgent.reason == "unseen_done" ? "done" : urgent.reason.replacingOccurrences(of: "_", with: " "))
                    .font(AppFont.ui(11))
                    .foregroundStyle(urgent.rank == 1 ? theme.yellow : urgent.rank == 2 ? theme.red : theme.green)
            }
            Text("\(header.count)").foregroundStyle(theme.dim)
        }
    }
}

/// A workspace's line in All workspaces: its arrow, its name (a host's marked
/// remote), its path, and how many sessions it lists; collapsed, what in it
/// needs you.
struct WorkspaceHeaderRow: View {
    let header: WorkspaceHeader
    var isSelected = false
    var toggle: () -> Void = {}

    private var theme: AppTheme { .shared }

    var body: some View {
        let space = header.workspace
        let color = isSelected ? theme.bg : theme.cyan
        VStack(alignment: .leading, spacing: 1) {
            HStack(spacing: 6) {
                Text(header.collapsed ? "▸" : "▾").foregroundStyle(isSelected ? theme.bg : theme.dim)
                    .frame(width: GroupHeaderRow.arrowWidth, alignment: .leading)
                    .contentShape(Rectangle())
                    .onTapGesture(perform: toggle)
                    .help(header.collapsed ? "Expand" : "Collapse")
                Image(systemName: space.symbol).font(AppFont.ui(11)).foregroundStyle(color).frame(width: 12)
                    .help(space.host.isEmpty ? "Workspace" : "A workspace on \(space.host)")
                Text(space.title).fontWeight(.bold).foregroundStyle(color).lineLimit(1)
                Spacer(minLength: 0)
                if header.collapsed, let urgent = header.urgent {
                    Text(urgent.reason == "unseen_done" ? "done" : urgent.reason.replacingOccurrences(of: "_", with: " "))
                        .font(AppFont.ui(11))
                        .foregroundStyle(urgent.rank == 1 ? theme.yellow : urgent.rank == 2 ? theme.red : theme.green)
                }
                Text("\(header.count)").foregroundStyle(isSelected ? theme.bg : theme.dim)
            }
            if !space.description.isEmpty || space.shownPath != nil {
                Text([space.shownPath, space.description.nilIfEmpty].compactMap { $0 }.joined(separator: " · "))
                    .font(AppFont.ui(11))
                    .foregroundStyle(isSelected ? theme.bg : theme.dim)
                    .lineLimit(1)
                    .truncationMode(.tail)
                    .padding(.leading, GroupHeaderRow.level + 12)
                    .help(space.description)
            }
        }
        .padding(.horizontal, 12)
        .padding(.top, 12)
        .padding(.bottom, 2)
        .background(isSelected ? theme.cyan : Color.clear)
        .accessibilityLabel("Workspace " + space.title)
    }
}

/// Opens a workspace's links in their app: the browser, for a web page.
enum WorkspaceLinks {
    static func open(_ link: WorkspaceLink) {
        guard let url = URL(string: link.url), url.scheme != nil else { return }
        NSWorkspace.shared.open(url)
    }
}

/// Marks where a set starts, so its line doesn't seem to belong to the row above.
struct SetLabelRow: View {
    var isSelected = false
    /// Unread messages across the set, for the Inbox.
    var unread = 0
    var isCursor = false
    /// How many levels in it sits, as its sessions do.
    var depth = 0

    private var theme: AppTheme { .shared }

    var body: some View {
        HStack(spacing: 6) {
            SetLinkMark(link: .first).stroke(isSelected ? theme.bg : theme.fg, lineWidth: 1).frame(width: 8)
            Text("set").font(AppFont.ui(11)).foregroundStyle(isSelected ? theme.bg : theme.dim)
            Spacer(minLength: 0)
            if unread > 0 {
                Label("\(unread)", systemImage: "envelope.badge")
                    .font(AppFont.ui(11))
                    .foregroundStyle(isSelected ? theme.bg : theme.blue)
                    .help(unread == 1 ? "1 unread message in this set" : "\(unread) unread messages in this set")
            }
        }
        .padding(.leading, 12 + CGFloat(depth) * GroupHeaderRow.level)
        .padding(.trailing, 12)
        .frame(height: 22)
        .background(isSelected ? theme.yellow : Color.clear)
        .overlay {
            if isCursor {
                Rectangle().strokeBorder(isSelected ? theme.bg : theme.fg, lineWidth: 1)
            }
        }
    }
}

struct SessionRow: View {
    let session: Session
    let link: SetLink
    let isSelected: Bool
    /// Showing in a pane, though not the focused one.
    let isVisible: Bool
    /// In a set, with its pane closed: greyed out, though the set's line isn't.
    let isClosed: Bool
    /// Where the sidebar's keyboard cursor is, and whether it's marked with x.
    let isCursor: Bool
    let isMarked: Bool
    /// Unread items in the Inbox's queue.
    let unread: Int
    /// The number key that shows it, while the sidebar has the keyboard.
    var number: Int?
    /// Shows the session's working directory under its icon.
    var showsFolder = false
    /// How many levels in it sits: in a group, its icon is under the group's.
    var depth = 0
    /// Where it runs: a host's badge, or shared from this Mac.
    var place: SessionPlace? = nil
    /// A scheduled job started or continues it (Session.scheduledNote): a clock
    /// beside its name, with this as its tooltip.
    var scheduled: String? = nil
    /// Why it's muted here, if it is: a crossed-out bell beside its name.
    var muted: MuteList.Reason? = nil
    /// The session that started it, said in its tooltip.
    var startedFrom: String? = nil
    /// The sessions it started that are listed under it, behind an arrow.
    var children: SidebarRow.Children = .none
    var toggleChildren: () -> Void = {}

    private var theme: AppTheme { .shared }

    private var help: String {
        [session.details, startedFrom, scheduled, place?.help].compactMap { $0 }.joined(separator: "\n")
    }

    /// The arrow that shows or hides the sessions it started.
    @ViewBuilder private var childrenArrow: some View {
        switch children {
        case .none: EmptyView()
        case .shown(let n), .hidden(let n):
            let shown = children == .shown(n)
            let what = n == 1 ? "the session it started" : "the \(n) sessions it started"
            Text(shown ? "▾" : "▸").foregroundStyle(isSelected ? theme.bg : theme.dim)
                .frame(width: GroupHeaderRow.arrowWidth, alignment: .leading)
                .contentShape(Rectangle())
                .onTapGesture(perform: toggleChildren)
                .help(shown ? "Hide \(what)" : "Show \(what)")
                .accessibilityLabel(shown ? "Hide \(what)" : "Show \(what)")
                .accessibilityAddTraits(.isButton)
        }
    }

    private var accessibilityName: String {
        [session.displayName, scheduled == nil ? nil : "scheduled", muted == nil ? nil : "muted", place?.hostBadge].compactMap { $0 }.joined(separator: ", ")
    }

    /// A host's folder is as it gave it: this Mac's home means nothing there.
    private var folder: String? {
        guard showsFolder, !session.cwd.isEmpty || session.isOnHost else { return nil }
        return session.isOnHost ? session.cwd : (session.cwd as NSString).abbreviatingWithTildeInPath
    }

    var body: some View {
        HStack(spacing: 6) {
            if link != .none {
                SetLinkMark(link: link).stroke(isSelected ? theme.bg : theme.fg, lineWidth: 1).frame(width: 8)
            }
            if isMarked {
                Text("x").fontWeight(.bold).foregroundStyle(isSelected ? theme.bg : theme.red)
            }
            VStack(alignment: .leading, spacing: 1) {
                HStack(spacing: 6) {
                    // In the margin, so its icon lines up with its siblings'.
                    mark.overlay(alignment: .leading) { childrenArrow.offset(x: -GroupHeaderRow.arrowWidth - 2) }
                    Text(session.displayName)
                        .fontWeight(isSelected ? .bold : .regular)
                        .foregroundStyle(isSelected ? theme.bg : theme.fg)
                        .lineLimit(1)
                        .truncationMode(.middle)
                    if let scheduled {
                        Image(systemName: "clock")
                            .font(AppFont.ui(11))
                            .foregroundStyle(isSelected ? theme.bg : theme.magenta)
                            .help(scheduled)
                            .accessibilityHidden(true)
                    }
                    if let muted {
                        MutedMark(reason: muted, isSelected: isSelected)
                    }
                    Spacer(minLength: 4)
                    if unread > 0 {
                        Text("\(unread)").fontWeight(.bold).foregroundStyle(isSelected ? theme.bg : theme.blue)
                    } else if session.unseen && !isSelected {
                        Text("•").foregroundStyle(theme.blue)
                    }
                    if let shared = place?.shared {
                        Text(shared)
                            .font(AppFont.ui(11))
                            .foregroundStyle(isSelected ? theme.bg : theme.cyan)
                            .lineLimit(1)
                    }
                    Text(place?.note ?? session.status)
                        .font(AppFont.ui(11))
                        .foregroundStyle(isSelected ? theme.bg : theme.dim)
                        .lineLimit(1)
                    if let number {
                        Text("\(number)")
                            .font(AppFont.ui(11))
                            .fontWeight(.bold)
                            .foregroundStyle(isSelected ? theme.bg : theme.yellow)
                    }
                }
                if let folder {
                    // Lined up with the icon. The end of a long path matters most.
                    HStack(spacing: 6) {
                        if let badge = place?.hostBadge {
                            Text(badge)
                                .foregroundStyle(isSelected ? theme.bg : theme.cyan)
                                .lineLimit(1)
                                .layoutPriority(1)
                        }
                        Text(folder)
                            .foregroundStyle(isSelected ? theme.bg : theme.dim)
                            .lineLimit(1)
                            .truncationMode(.head)
                            .help(session.folderHelp)
                        Spacer(minLength: 4)
                        // Under the status: what it runs in.
                        Text(session.harnessTitle)
                            .foregroundStyle(isSelected ? theme.bg : theme.dim)
                            .lineLimit(1)
                            .layoutPriority(1)
                    }
                    .font(AppFont.ui(11))
                }
            }
            .opacity(isClosed || place?.dimmed == true ? 0.4 : 1)
        }
        .help(help)
        .accessibilityLabel(accessibilityName)
        .padding(.leading, 12 + CGFloat(depth) * GroupHeaderRow.level)
        .padding(.trailing, 12)
        .frame(height: folder == nil ? 22 : 38)
        .background(isSelected ? theme.yellow : (isVisible ? Color(nsColor: theme.line) : Color.clear))
        .overlay {
            if isCursor {
                Rectangle().strokeBorder(isSelected ? theme.bg : theme.fg, lineWidth: 1)
            }
        }
    }

    private var mark: some View { SessionMark(session: session, onBar: isSelected) }
}

/// The line joining a set's rows. It's drawn rather than typed, so it meets the
/// next row whatever the font's line height.
nonisolated struct SetLinkMark: Shape {
    let link: SetLink

    func path(in rect: CGRect) -> Path {
        var path = Path()
        let x = rect.minX + 0.5
        path.move(to: CGPoint(x: x, y: link == .first ? rect.midY : rect.minY))
        path.addLine(to: CGPoint(x: x, y: link == .last ? rect.midY : rect.maxY))
        path.move(to: CGPoint(x: x, y: rect.midY))
        path.addLine(to: CGPoint(x: rect.maxX, y: rect.midY))
        return path
    }
}

/// What a key does while the sidebar has the keyboard.
enum SidebarKey: Equatable {
    case up, down, toggleMark, open, leave
    /// On a group's header, or a session with sessions it started: collapse it, or expand it.
    case collapse, expand
    /// Shows the session with this number, from 1.
    case number(Int)
    /// Shows the next session that needs you.
    case nextAttention

    /// The number row's key codes for 1 to 9, which don't depend on the layout.
    static let numberKeyCodes = KeyName.digitCodes

    /// The list keys from the keymap: by default the arrows, ⌃J ⌃K or j k move, x
    /// marks, return opens, tab goes to the next that needs you and escape leaves.
    /// 1 to 9 show that session.
    static func from(keyCode: UInt16, flags: NSEvent.ModifierFlags, keys: Keymap = .shared) -> SidebarKey? {
        let combo = KeyCombo(key: keyCode, mods: KeyCombo.Mods(flags))
        if combo.mods.isEmpty, let index = numberKeyCodes.firstIndex(of: keyCode) {
            return .number(index + 1)
        }
        switch keys.action(for: combo, among: [.up, .down, .left, .right, .open, .back, .mark, .nextNeedingYou]) {
        case .up: return .up
        case .down: return .down
        case .left: return .collapse
        case .right: return .expand
        case .open: return .open
        case .back: return .leave
        case .mark: return .toggleMark
        case .nextNeedingYou: return .nextAttention
        default: return nil
        }
    }
}

/// Receives the keyboard for the sidebar. A SwiftUI focus request can't take it
/// from a terminal surface.
final class SidebarKeyView: NSView {
    var onFocus: ((Bool) -> Void)?
    var onKey: ((SidebarKey) -> Void)?

    override var acceptsFirstResponder: Bool { true }

    override func becomeFirstResponder() -> Bool {
        onFocus?(true)
        return true
    }

    override func resignFirstResponder() -> Bool {
        onFocus?(false)
        return true
    }

    override func keyDown(with event: NSEvent) {
        if let key = SidebarKey.from(keyCode: event.keyCode, flags: event.modifierFlags) {
            onKey?(key)
        } else {
            super.keyDown(with: event)
        }
    }
}

private struct SidebarKeyHost: NSViewRepresentable {
    let view: SidebarKeyView

    func makeNSView(context: Context) -> SidebarKeyView { view }
    func updateNSView(_ nsView: SidebarKeyView, context: Context) {}
}

/// A session's sub-agents, under it in the sidebar: a line with how many, which
/// opens to list them. Clicking one opens its transcript.
struct SubagentRows: View {
    let agents: [Subagent]
    /// How far in the line starts; the sub-agents are a level further.
    var inset: CGFloat = 24
    /// Each sub-agent's type, where there's room for it.
    var showsType = false
    @Binding var open: Bool
    let select: (Subagent) -> Void

    private var theme: AppTheme { .shared }

    var body: some View {
        let running = agents.filter(\.isRunning).count
        VStack(alignment: .leading, spacing: 0) {
            HStack(spacing: 6) {
                Text(open ? "▾" : "▸").foregroundStyle(theme.dim).frame(width: 10, alignment: .leading)
                Text(agents.count == 1 ? "1 sub-agent" : "\(agents.count) sub-agents").foregroundStyle(theme.dim)
                if running > 0 {
                    Text("· \(running) running").foregroundStyle(theme.yellow)
                }
                Spacer(minLength: 0)
            }
            .font(AppFont.ui(11))
            .padding(.leading, inset)
            .padding(.trailing, 12)
            .frame(height: 20)
            .contentShape(Rectangle())
            .onTapGesture { open.toggle() }
            .help(open ? "Hide its sub-agents" : "Show its sub-agents")
            if open {
                ForEach(agents) { agent in
                    SubagentLabel(agent: agent, showsType: showsType)
                        .font(AppFont.ui(12))
                        .padding(.leading, inset + 16)
                        .padding(.trailing, 12)
                        .frame(height: 20)
                        .onTapGesture { select(agent) }
                        .help("Open its transcript")
                }
            }
        }
    }
}
