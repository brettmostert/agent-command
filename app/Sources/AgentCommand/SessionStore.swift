import AppKit
import Observation
import UserNotifications

/// The daemon's sessions, kept current for the UI. Everything here is on the
/// main thread; daemon calls run on background queues.
@Observable
final class SessionStore {
    var sessions: [Session] = []
    private(set) var archived: [Session] = []
    var selectedID: String? {
        didSet {
            guard selectedID != oldValue, !reflecting else { return }
            // Selecting a session makes its group what ⌘N starts in.
            selectedGroupKey = nil
            selectedWorkspaceKey = nil
            onSelect?(selected)
        }
    }
    /// The group whose header you selected in the sidebar, by key: ⌘N starts in it.
    private(set) var selectedGroupKey: String?
    @ObservationIgnored private var reflecting = false
    /// Sessions showing in panes, the selected one among them.
    private(set) var visibleIDs: Set<String> = []
    /// Whether side by side shows in place of the panes.
    private(set) var showsSideBySide = false
    /// The daemon's sets: each set's id and its listed sessions, in order.
    var sets: [String: [String]] = [:]
    /// Each set's sessions, in order.
    var setMembers: [[String]] { sets.keys.sorted().compactMap { sets[$0] } }
    /// Called with the daemon's sets when they change, so the panes follow.
    @ObservationIgnored var onSetsChanged: (([String: [String]]) -> Void)?
    /// Sessions in a set whose pane is closed.
    private(set) var closedIDs: Set<String> = []
    private(set) var problem: String?
    /// Asked before sessions leave a fan-out, which is for good: the sessions
    /// and the fan-out. False keeps them where they are; with none, they move.
    @ObservationIgnored var confirmLeavingFanOut: (([Session], SessionGroup) -> Bool)?
    /// The Inbox's queue: what's left to deal with, in arrival order.
    var queue: [InboxItem] = []
    /// Covers the panes, so you're not looking at what they show.
    var inboxOpen = false
    /// Scheduled jobs, by name.
    var jobs: [Job] = []
    /// Waking the Mac for jobs; nil when the daemon can't.
    var wake: WakeState?
    /// The web UI; nil when the daemon has none.
    var web: WebState?
    /// The groups sessions can go in, in order.
    var groups: [SessionGroup] = []
    /// Every group, archived ones too, for the Archived section.
    private(set) var allGroups: [SessionGroup] = []
    /// The live workspaces: this Mac's and each host's.
    var workspaces: [Workspace] = []
    /// Every workspace, archived ones too, for the Archived section.
    private(set) var allWorkspaces: [Workspace] = []
    /// The workspace whose header you clicked in All workspaces, by key: ⌘N
    /// starts in it, with nothing else selected.
    private(set) var selectedWorkspaceKey: String?
    /// Hosting, for Remote sessions; nil when the daemon has none.
    private(set) var remote: RemoteStatus?
    /// Called with Hosting's status, from each snapshot.
    @ObservationIgnored var onRemote: ((RemoteStatus?) -> Void)?
    /// acmd's Tailscale node, from each snapshot.
    @ObservationIgnored var onTailscale: ((TailscaleStatus?) -> Void)?
    /// The Remote hosts this Mac uses sessions on, and their connections.
    private(set) var remoteHosts: [RemoteHost] = []
    /// What's wrong with the host, from the daemon: config.toml with a mistake, for one.
    private(set) var health: [HealthItem] = []
    /// The health ids this app dismissed: the daemon keeps them, by client id.
    private(set) var dismissed: Set<String> = []
    /// What the host and this Mac can do.
    private(set) var features: HostFeatures?
    /// acmd's version, and a newer release if there is one.
    private(set) var update: UpdateState?
    /// Told once, with the first snapshot's health: launch's setup offer.
    @ObservationIgnored var onFirstHealth: (([HealthItem]) -> Void)?
    /// Told each time the health list changes.
    @ObservationIgnored var onHealth: (([HealthItem]) -> Void)?
    @ObservationIgnored private var healthArrived = false
    /// The daemon's health, setup and report ops.
    @ObservationIgnored var healthClient = HealthClient()
    /// Where changes to many sessions go (mutate with ids); tests swap it.
    @ObservationIgnored var mutations: DaemonCalls = DaemonSocketCalls()
    /// Where job saves go: the daemon, or a test's fake.
    @ObservationIgnored var jobCalls: DaemonCalls = DaemonSocketCalls()

    /// Stops showing a warning in this app, or shows it again.
    func setDismissed(_ id: String, _ on: Bool) {
        if on { dismissed.insert(id) } else { dismissed.remove(id) }
        let keep = dismissed
        if on {
            healthClient.dismiss(id, client: clientID)
        } else {
            // Restoring one: restore all, then dismiss the rest again.
            healthClient.dismiss(nil, client: clientID) { [weak self] _ in
                guard let self else { return }
                for other in keep { self.healthClient.dismiss(other, client: self.clientID) }
            }
        }
    }

    /// Shows every warning again.
    func restoreDismissed() {
        dismissed = []
        healthClient.dismiss(nil, client: clientID)
    }
    /// Which sessions the sidebar lists; kept for next time.
    var filter = SidebarFilter.load() {
        didSet { if filter != oldValue { filter.save(defaults) } }
    }
    /// How the sidebar lists them: groups or a list, the sort, and what's
    /// collapsed. This app's own view, kept for next time.
    var options = SidebarOptions.load() {
        didSet { if options != oldValue { options.save(defaults) } }
    }
    /// Whether the sidebar is collapsed to its strip, and its width; kept for next time.
    var sidebarSize = SidebarSize.load() {
        didSet { if sidebarSize != oldValue { sidebarSize.save(defaults) } }
    }
    /// What this app has muted (MuteList); kept for next time.
    var muted = MuteList.load() {
        didSet { if muted != oldValue { muted.save(defaults) } }
    }
    @ObservationIgnored var defaults = UserDefaults.standard
    /// The daemon's Remote host ops; tests swap its calls.
    @ObservationIgnored var remoteClient = RemoteHostsClient()

    /// Whether the sidebar has the keyboard, and its cursor and marks while it does.
    private(set) var sidebarFocused = false
    private(set) var cursorID: String?
    private(set) var markedIDs: Set<String> = []

    /// Called when the selection changes.
    @ObservationIgnored var onSelect: ((Session?) -> Void)?
    /// Called to show a session without resuming it.
    @ObservationIgnored var onLook: ((String) -> Void)?
    /// Called with the ids of the listed sessions when they change.
    @ObservationIgnored var onListChanged: ((Set<String>) -> Void)?
    /// Called when a Remote host's state changes.
    @ObservationIgnored var onHostsChanged: (() -> Void)?
    /// Called with items new since the app started.
    @ObservationIgnored var onNewItems: (([InboxItem]) -> Void)?
    /// Whether the main window is open: closing it leaves the app running in the background.
    @ObservationIgnored var isWindowShown = true
    /// Whether you're in the main window, as against another app or the app in the background.
    /// (No app at all, as in tests run in any order, is not in front.)
    var isInMainWindow: Bool { NSApp?.isActive == true && isWindowShown }
    @ObservationIgnored private var news: InboxNews?
    /// Called when the queue changes, for an open Inbox.
    @ObservationIgnored var onInboxChanged: (() -> Void)?
    /// Called with the sessions whose status changed, for an open Inbox: a prompt
    /// or an answer moves a session on, and its history has changed.
    @ObservationIgnored var onStatusChanged: ((Set<String>) -> Void)?
    /// Called with the daemon's recent notices, whenever its state is read.
    @ObservationIgnored var onNotices: (([Notice]) -> Void)?
    /// Called once with the saved pane layout, after the first list of sessions.
    @ObservationIgnored var onLayoutLoaded: ((String) -> Void)?

    var selected: Session? { sessions.first { $0.id == selectedID } }

    /// Shows what the panes show, without asking them to change.
    func reflect(selected id: String?, visible: Set<String>, closed: Set<String>, sideBySide: Bool = false) {
        if sideBySide != showsSideBySide { showsSideBySide = sideBySide }
        reflecting = true
        selectedID = id
        reflecting = false
        if visible != visibleIDs { visibleIDs = visible }
        markLookedAtSeen()
        if closed != closedIDs { closedIDs = closed }
    }

    /// The sidebar's rows: group headers and the sessions the filter lists,
    /// in the one workspace shown, or under each workspace's header.
    var sidebarRows: [SidebarRow] { rows(options) }

    /// What the collapsed sidebar counts, in sidebar order: every session in the
    /// workspace and filter shown, those in collapsed groups too.
    var stripSessions: [Session] {
        var open = options
        open.collapsed = []
        open.collapsedSpaces = []
        return rows(open).compactMap(\.session)
    }

    private func rows(_ options: SidebarOptions) -> [SidebarRow] {
        let filter = shownFilter
        let listed = sessions.filter(filter.includes)
        if let shown = shownWorkspace {
            return SidebarLayout.rows(sessions: listed.filter { $0.workspaceKey == shown.key },
                                      groups: groups.filter { $0.workspaceKey == shown.key }, sets: setMembers,
                                      options: options, filtering: filter != .all, workspace: shown.id)
        }
        return SidebarLayout.workspaceRows(sessions: listed, groups: groups, workspaces: workspaces, sets: setMembers,
                                           options: options, filtering: filter != .all)
    }

    // MARK: Workspaces

    /// The one workspace the sidebar shows, while it's live; nil is all of them.
    var shownWorkspace: Workspace? {
        options.workspace.flatMap { key in workspaces.first { $0.key == key } }
    }

    /// Shows one workspace, or (nil) all of them.
    func showWorkspace(_ key: String?) {
        options.workspace = key
        selectedWorkspaceKey = nil
    }

    /// Shows the next workspace (or the one before), going through All first.
    func showNextWorkspace(_ step: Int) {
        let keys: [String?] = [nil] + SidebarLayout.orderedWorkspaces(workspaces).map(\.key)
        let at = keys.firstIndex(of: shownWorkspace?.key) ?? 0
        showWorkspace(keys[((at + step) % keys.count + keys.count) % keys.count])
    }

    /// The workspace a new session, group or folder goes in, with nothing
    /// closer: the header you clicked, else the one shown.
    var contextWorkspace: Workspace? {
        selectedWorkspaceKey.flatMap { key in workspaces.first { $0.key == key } } ?? shownWorkspace
    }

    /// A click on a workspace's header: ⌘N starts in it.
    func selectWorkspace(_ key: String) {
        selectedWorkspaceKey = key
        selectedGroupKey = nil
    }

    /// The workspace with key, live or archived.
    func workspace(key: String) -> Workspace? {
        SidebarLayout.workspace(key, in: allWorkspaces) ?? SidebarLayout.workspace(key, in: workspaces)
    }

    /// Collapses a workspace's header in All workspaces, or opens it again.
    func toggleCollapsed(workspace key: String) { options.toggleCollapsed(workspace: key) }

    /// A change to workspaces, or to what's in one: all on one host.
    nonisolated struct WorkspaceMutation: Encodable, Equatable {
        let kind: String
        var host: String?
        var workspace_id: String?
        var group_id: String?
        var text: String?
        var description: String?
        var path: String?
        var links: [WorkspaceLink]?
        var flag: Bool?
        var after: String?
        var before: String?
        var targets: [Target]?
    }

    /// Sends a change to workspaces: done gets the daemon's answer, or a
    /// failure is the app's problem.
    private func sendWorkspace(_ m: WorkspaceMutation, failure: String, done: @escaping (Data) -> Void = { _ in },
                               failed: ((Error) -> Bool)? = nil) {
        let data = (try? JSONEncoder().encode(m)) ?? Data()
        mutations.call("mutate", data) { [weak self] result in
            switch result {
            case .success(let reply): done(reply)
            case .failure(let error):
                if failed?(error) == true { return }
                self?.problem = "\(failure): \(errorText(error))"
            }
        }
    }

    /// Makes a workspace on this Mac, or on a host. made gets it once it's made.
    func createWorkspace(_ name: String, description: String = "", path: String = "", links: [WorkspaceLink] = [], on host: String = "",
                         made: @escaping (Workspace) -> Void = { _ in }) {
        let m = WorkspaceMutation(kind: "workspace.create", host: host.nilIfEmpty, text: name, description: description,
                                  path: path, links: links)
        sendWorkspace(m, failure: "Couldn't make the workspace") { reply in
            guard var made_ = try? JSONDecoder().decode(Workspace.self, from: reply) else { return }
            made_.host = host
            made(made_)
        }
    }

    /// Sets a workspace's name, description, path and links.
    func editWorkspace(_ key: String, name: String, description: String, path: String, links: [WorkspaceLink]) {
        guard let w = workspace(key: key) else { return }
        sendWorkspace(WorkspaceMutation(kind: "workspace.edit", host: w.host.nilIfEmpty, workspace_id: w.id, text: name,
                                        description: description, path: path, links: links),
                      failure: "Couldn't change the workspace")
    }

    /// What a workspace's archive takes: its live groups and sessions.
    func members(ofWorkspace key: String) -> (groups: [SessionGroup], sessions: [Session]) {
        (groups.filter { $0.workspaceKey == key }, sessions.filter { $0.workspaceKey == key })
    }

    /// Archives a workspace, its groups and its sessions; running ones stop.
    /// The default can't be.
    func archiveWorkspace(_ key: String) {
        guard let w = workspace(key: key), !w.isDefault else { return }
        if options.workspace == key { showWorkspace(nil) }
        if selectedWorkspaceKey == key { selectedWorkspaceKey = nil }
        sendWorkspace(WorkspaceMutation(kind: "workspace.archive", host: w.host.nilIfEmpty, workspace_id: w.id),
                      failure: "Couldn't archive the workspace")
    }

    /// Asks for a new name for an archived workspace whose own is taken: it,
    /// whether its sessions come back too, and a name that's free.
    var onUnarchiveWorkspaceClash: ((Workspace, Bool, String) -> Void)?

    /// Brings an archived workspace back, with the groups archived with it, and
    /// with sessions its sessions too, paused; under name, if it's given.
    func unarchiveWorkspace(_ key: String, sessions: Bool, as name: String? = nil) {
        guard let w = workspace(key: key), w.isArchived else { return }
        let m = WorkspaceMutation(kind: "workspace.unarchive", host: w.host.nilIfEmpty, workspace_id: w.id, text: name,
                                  flag: sessions ? true : nil)
        sendWorkspace(m, failure: "Couldn't unarchive the workspace", failed: { [weak self] error in
            guard (error as? DaemonError)?.code == "conflict", let self, let ask = self.onUnarchiveWorkspaceClash else { return false }
            let taken = self.workspaces.filter { $0.host == w.host }.map(\.name)
            ask(w, sessions, SessionGroup.freeName(name ?? w.name, taken: taken))
            return true
        })
    }

    /// Moves a workspace one place up or down among its host's.
    func moveWorkspace(_ key: String, by step: Int) {
        guard let w = workspace(key: key) else { return }
        let ordered = SidebarLayout.orderedWorkspaces(workspaces).filter { $0.host == w.host }
        guard let at = ordered.firstIndex(where: { $0.key == key }), ordered.indices.contains(at + step) else { return }
        let next = ordered[at + step]
        sendWorkspace(WorkspaceMutation(kind: "workspace.move", host: w.host.nilIfEmpty, workspace_id: w.id,
                                        after: step > 0 ? next.id : nil, before: step < 0 ? next.id : nil),
                      failure: "Couldn't move the workspace")
    }

    /// Moves a group, with what's in it, to the top of a workspace on its host.
    func moveGroup(_ key: String, toWorkspace workspaceKey: String) {
        guard let group = group(key: key), let w = workspace(key: workspaceKey), w.host == group.host else { return }
        sendWorkspace(WorkspaceMutation(kind: "group.workspace", host: group.host.nilIfEmpty, workspace_id: w.id, group_id: group.id),
                      failure: "Couldn't move the group")
    }

    /// Moves sessions to a workspace's No group: only those on its host.
    func moveSessions(_ ids: [String], toWorkspace workspaceKey: String) {
        guard let w = workspace(key: workspaceKey) else { return }
        moveSessions(ids, to: SidebarLayout.noGroupKey(w.host, workspace: w.id))
    }

    /// The sessions you can see in the sidebar, top to bottom: what the numbers and
    /// the cursor go by. Those in a collapsed group aren't among them.
    var sidebarIDs: [String] { SidebarLayout.sessionIDs(sidebarRows) }

    /// Collapses a group to its header, or opens it again.
    func toggleCollapsed(_ groupID: String) {
        if options.collapsed.remove(groupID) == nil { options.collapsed.insert(groupID) }
    }

    func setCollapsed(_ key: String, _ collapsed: Bool) {
        if collapsed { options.collapsed.insert(key) } else { options.collapsed.remove(key) }
    }

    /// Selects a group's header: the cursor goes to it, and ⌘N starts in the group.
    func selectGroup(_ key: String) {
        selectedGroupKey = key
        cursorID = SidebarLayout.headerID(key)
    }

    /// The group you focused, while it's live.
    var focusedGroup: SessionGroup? { options.focused.flatMap { group(key: $0) } }

    /// Opens one group and collapses the others, or (nil) brings back what was collapsed.
    func focusGroup(_ key: String?) {
        if let key { options.focus(key, groups: groups) } else { options.clearFocus() }
    }

    /// The group ⌘N starts a session in; nil is no group.
    var newSessionGroup: SessionGroup? {
        SidebarLayout.newSessionGroup(selectedGroup: selectedGroupKey, selected: selected, focused: options.focused, groups: groups)
    }

    /// Where ⌘N starts a session: its host, folder and group (SidebarLayout.newSessionPlace).
    var newSessionPlace: NewSessionPlace {
        SidebarLayout.newSessionPlace(selectedGroup: selectedGroupKey, selected: selected, focused: options.focused,
                                      groups: groups, sessions: sessions, workspaces: workspaces, workspace: contextWorkspace)
    }

    /// The Archived section, by group: the one workspace shown's.
    var archivedSections: [ArchivedSection] {
        guard let shown = shownWorkspace else { return SidebarLayout.archivedSections(sessions: archived, groups: allGroups) }
        return SidebarLayout.archivedSections(sessions: archived.filter { $0.workspaceKey == shown.key },
                                              groups: allGroups.filter { $0.workspaceKey == shown.key })
    }

    /// The Archived section for All workspaces: each workspace's part, under its name.
    var archivedBlocks: [ArchivedBlock] {
        SidebarLayout.archivedBlocks(sessions: archived, groups: allGroups, workspaces: allWorkspaces)
    }

    /// How many sessions the Archived section holds, in the workspace shown.
    var archivedCount: Int {
        guard let shown = shownWorkspace else { return archived.count }
        return archived.filter { $0.workspaceKey == shown.key }.count
    }

    /// The hosts the sidebar's filter offers.
    var filterHosts: [String] { SidebarFilter.hostNames(known: remoteHosts, sessions: sessions) }

    /// The filter as it applies now: a host that's gone lists everything.
    var shownFilter: SidebarFilter { filter.effective(hosts: filterHosts) }

    /// What a session's row says about where it runs. clients counts the
    /// connections attached to it, for one shared from this Mac.
    func place(of session: Session, clients: [String: Int] = [:]) -> SessionPlace {
        SessionPlace(session, hosts: remoteHosts, clients: clients[session.id] ?? 0)
    }

    /// Whether a session is on a Remote host you disconnected.
    func isDisconnected(_ session: Session) -> Bool {
        session.isOnHost && remoteHosts.first { $0.name == session.hostName }?.isDisconnected == true
    }

    /// The sidebar takes or gives up the keyboard. Marks only last while it has it.
    func setSidebarFocused(_ focused: Bool) {
        guard focused != sidebarFocused else { return }
        sidebarFocused = focused
        markedIDs = []
        // With nothing selected, the first session: a header would select
        // its group just by taking the keyboard. ↑ still reaches it.
        if focused {
            cursorID = selectedGroupKey.map(SidebarLayout.headerID) ?? selectedID
                ?? SidebarLayout.sessionIDs(sidebarRows).first ?? cursorIDs.first
        }
    }

    /// What the cursor stops on: group headers and the sessions you can see.
    var cursorIDs: [String] { SidebarLayout.cursorIDs(sidebarRows) }

    /// Puts the cursor on a row. On a header, it selects the group; on a
    /// session, the session's group is the context again.
    func setCursor(_ id: String) {
        cursorID = id
        selectedGroupKey = SidebarLayout.groupKey(cursor: id)
    }

    /// The session numbered n, from 1, counting down the sidebar.
    func sessionID(number n: Int) -> String? {
        let ids = sidebarIDs
        return n >= 1 && n <= ids.count ? ids[n - 1] : nil
    }

    /// Sessions that need you, as the daemon ranks them: the most urgent first,
    /// and within a rank the one waiting longest. Whatever the filter shows, so
    /// nothing that needs you is missed.
    var attentionIDs: [String] {
        sessions.filter { !$0.isArchived && $0.attention != nil }.sorted { a, b in
            let (x, y) = (a.attention!, b.attention!)
            if x.rank != y.rank { return x.rank < y.rank }
            if x.sinceDate != y.sinceDate { return x.sinceDate < y.sinceDate }
            return a.id < b.id
        }.map(\.id)
    }

    /// The next session that needs you after the selected one, going round; nil when
    /// none does.
    var nextAttentionID: String? {
        let ids = attentionIDs
        guard let selectedID, let index = ids.firstIndex(of: selectedID) else { return ids.first }
        return ids[(index + 1) % ids.count]
    }

    /// Shows a session, and moves the sidebar's cursor to it while it has the keyboard.
    /// One the filter hides brings everything back into the list.
    func show(_ id: String) {
        if let session = sessions.first(where: { $0.id == id }), !shownFilter.includes(session) { filter = .all }
        if sidebarFocused { cursorID = id }
        selectedID = id
    }

    /// Shows the next session an icon of the collapsed sidebar counts.
    func showNextInStrip(_ kind: SidebarStrip.Kind) {
        if let id = SidebarStrip.next(kind, in: stripSessions, after: selectedID) { look(at: id) }
    }

    /// Shows a session in the panes without resuming it, as a click on its row
    /// does: you may only be looking. Where you are is that session's group and
    /// workspace again, not a header's.
    func look(at id: String) {
        selectedGroupKey = nil
        selectedWorkspaceKey = nil
        onLook?(id)
    }

    func moveCursor(by step: Int) {
        let ids = cursorIDs
        guard !ids.isEmpty else { return }
        guard let cursorID, let index = ids.firstIndex(of: cursorID) else {
            setCursor(ids[0])
            return
        }
        setCursor(ids[max(0, min(ids.count - 1, index + step))])
    }

    func toggleMarkAtCursor() {
        guard let cursorID else { return }
        if markedIDs.remove(cursorID) == nil { markedIDs.insert(cursorID) }
    }

    /// What an action applies to, in sidebar order: what's marked, else the cursor
    /// while the sidebar has the keyboard, else the selected session.
    var actionTargets: [Session] {
        let ids: Set<String>
        switch (sidebarFocused, cursorID) {
        case (true, _) where !markedIDs.isEmpty: ids = markedIDs
        case (true, let cursor?): ids = [cursor]
        default: ids = selectedID.map { [$0] } ?? []
        }
        return inSidebarOrder(ids)
    }

    /// What a right click on a row applies to: all that's marked if it's marked.
    func actionTargets(forRow session: Session) -> [Session] {
        markedIDs.contains(session.id) ? inSidebarOrder(markedIDs) : [session]
    }

    private func inSidebarOrder(_ ids: Set<String>) -> [Session] {
        let byID = Dictionary(uniqueKeysWithValues: sessions.map { ($0.id, $0) })
        return sidebarIDs.filter(ids.contains).compactMap { byID[$0] }
    }

    /// The sidebar's cursor and marks while it has the keyboard, to come back to.
    var sidebarState: (cursor: String?, marks: Set<String>)? {
        sidebarFocused ? (cursorID, markedIDs) : nil
    }

    func restoreSidebar(_ state: (cursor: String?, marks: Set<String>)) {
        cursorID = state.cursor
        markedIDs = state.marks
    }

    func clearMarks() {
        markedIDs = []
    }

    /// Renames sessions: to the name for one; the daemon numbers several in order.
    func rename(_ targets: [Session], to base: String) {
        mutateMany("session.rename", targets.map(\.id), text: base, failure: "Couldn't rename")
    }

    /// Archives sessions, leaving the cursor on the next row.
    func archive(_ targets: [Session]) {
        let gone = Set(targets.map(\.id))
        if let cursorID, gone.contains(cursorID) {
            let ids = sidebarIDs
            let index = ids.firstIndex(of: cursorID) ?? 0
            self.cursorID = ids[index...].first { !gone.contains($0) } ?? ids[..<index].last { !gone.contains($0) }
        }
        markedIDs = []
        mutateMany("session.archive", targets.map(\.id), failure: "Couldn't archive")
    }

    /// Clears the unseen mark on sessions you're looking at: on screen, with the app
    /// in front. Call it when any of that changes.
    func markLookedAtSeen() {
        guard isInMainWindow, !inboxOpen else { return }
        for item in queue where !item.read && visibleIDs.contains(item.sessionID) {
            if readInFlight.insert(item.id).inserted {
                setInboxRead(item.id, true) { self.readInFlight.remove(item.id) }
            }
        }
        let looked = sessions.filter { $0.unseen && visibleIDs.contains($0.id) }.map(\.id)
        for id in looked where seenInFlight.insert(id).inserted {
            let target = targets([id])
            run(failure: "Couldn't update the session") { conn in
                try conn.send("mutate", Mutation(kind: "session.seen", targets: target))
            } done: { _ in
                self.seenInFlight.remove(id)
            }
        }
    }

    @ObservationIgnored private var seenInFlight: Set<String> = []
    @ObservationIgnored private var readInFlight: Set<InboxKey> = []

    // MARK: Inbox

    func session(id: String) -> Session? {
        sessions.first { $0.id == id } ?? archived.first { $0.id == id }
    }

    /// The session that started this one, said for its tooltip: "Started
    /// from api". nil when none did, or it's gone.
    func startedFrom(_ session: Session) -> String? {
        guard !session.parentSession.isEmpty else { return nil }
        let parent = (sessions + archived).first { $0.id == session.parentSession && $0.hostName == session.hostName }
        return parent.map { "Started from \($0.displayName)" }
    }

    /// Sessions as ops name them: each on its host.
    func targets(_ ids: [String]) -> [Target] {
        ids.map { id in session(id: id)?.target ?? Target(id: id) }
    }

    /// The group with key (SessionGroup.key).
    func group(key: String) -> SessionGroup? { groups.first { $0.key == key } }

    /// Unread items in the queue, for one session or for all.
    func unreadCount(session id: String? = nil) -> Int {
        queue.filter { !$0.read && (id == nil || $0.sessionID == id) }.count
    }

    nonisolated private struct InboxMutation: Encodable {
        let kind: String
        let items: [ItemTarget]
        var flag = false
    }

    nonisolated private struct InboxRequest: Encodable {
        var host: String?
        let session_id: String?
        var limit: Int?
        var cursor: String?
    }

    /// The most a whole-list load takes, page by page: what the daemon kept
    /// in one read before paging.
    nonisolated static let inboxLoadMax = 500

    nonisolated private struct InboxAnswerRequest: Encodable {
        var host: String?
        let id: Int64
        let option: Int?
        let text: String?
    }

    /// Puts the number of unread messages on the app's Dock icon.
    private func showUnreadOnDock() {
        let unread = unreadCount()
        let label = unread > 0 ? String(unread) : nil
        // No app at all, as in tests run in any order: no Dock icon.
        guard let app = NSApp as NSApplication?, app.dockTile.badgeLabel != label else { return }
        app.dockTile.badgeLabel = label
        // Only an app bundle has a notification center.
        guard Bundle.main.bundleIdentifier != nil else { return }
        UNUserNotificationCenter.current().setBadgeCount(unread) { error in
            if let error { NSLog("dock badge: %@", error.localizedDescription) }
        }
    }

    /// The shortcut in the agent view: stops whatever is being read, or reads the
    /// latest message from the session on show.
    func toggleReadingSelected() {
        let speech = SpeechController.shared
        if speech.isSpeaking {
            speech.stop()
            return
        }
        guard let session = selected else { return }
        loadInbox(session: session.id) { items in
            if let latest = items.first {
                speech.speak(latest)
            } else {
                speech.fail("\(session.displayName) hasn't sent a message yet.")
            }
        }
    }

    /// The Inbox, newest first, up to inboxLoadMax items: one session's, or
    /// everyone's.
    func loadInbox(session: String?, done: @escaping ([InboxItem]) -> Void) {
        let host = session.flatMap { self.session(id: $0) }.flatMap { $0.isOnHost ? $0.hostName : nil }
        run(failure: "Couldn't read the inbox") { conn -> [InboxItem] in
            var items: [InboxItem] = []
            var cursor: String?
            repeat {
                let page: Page<InboxItem> = try conn.call(
                    "inbox", InboxRequest(host: host, session_id: session, limit: Page<InboxItem>.max, cursor: cursor))
                items += page.items
                // An empty page ends it too, whatever its cursor says.
                cursor = page.nextCursor.isEmpty || page.items.isEmpty ? nil : page.nextCursor
            } while cursor != nil && items.count < Self.inboxLoadMax
            return Array(items.prefix(Self.inboxLoadMax))
        } done: { done($0) }
    }

    /// One page of the Inbox, from cursor ("" for the newest).
    func loadInboxPage(session: String?, cursor: String = "", done: @escaping (Page<InboxItem>) -> Void) {
        let host = session.flatMap { self.session(id: $0) }.flatMap { $0.isOnHost ? $0.hostName : nil }
        run(failure: "Couldn't read the inbox") { conn -> Page<InboxItem> in
            try conn.call("inbox", InboxRequest(host: host, session_id: session, cursor: cursor.isEmpty ? nil : cursor))
        } done: { done($0) }
    }

    func setInboxRead(_ id: InboxKey, _ read: Bool, done: @escaping () -> Void = {}) {
        run(failure: "Couldn't update the item") { conn in
            try conn.send("mutate", InboxMutation(kind: "inbox.read", items: [ItemTarget(id)], flag: read))
        } done: { _ in done() }
    }

    func dismissInbox(_ id: InboxKey, done: @escaping () -> Void = {}) {
        run(failure: "Couldn't dismiss the item") { conn in
            try conn.send("mutate", InboxMutation(kind: "inbox.dismiss", items: [ItemTarget(id)]))
        } done: { _ in done() }
    }

    /// Types an answer into the item's session (on its host), then reports why
    /// it failed, if it did.
    func answerInbox(_ id: InboxKey, option: Int?, text: String?, done: @escaping (String?) -> Void) {
        let request = InboxAnswerRequest(host: id.host.isEmpty ? nil : id.host, id: id.id, option: option, text: text)
        queued("inbox.answer", { try $0.send("inbox.answer", request) }) { result in
            if case .failure(let error) = result { done(error.localizedDescription) } else { done(nil) }
        }
    }

    nonisolated private struct Mutation: Encodable {
        let kind: String
        let targets: [Target]
    }

    /// The daemon's connections; tests swap it.
    @ObservationIgnored var client = DaemonClient.shared
    /// The last of the store's calls: each waits for the one before, so they
    /// reach the daemon in order (a rename before a delete).
    @ObservationIgnored private var lastCall: Task<Void, Never>?

    /// Runs work on client after the store's earlier calls, then done with how
    /// it went, here on the main actor.
    private func queued<T: Sendable>(
        _ op: String, _ work: @escaping @Sendable (DaemonConnection) throws -> T,
        done: @escaping (Result<T, Error>) -> Void
    ) {
        let previous = lastCall
        let client = client
        lastCall = Task {
            await previous?.value
            do {
                done(.success(try await client.with(op, work)))
            } catch {
                done(.failure(error))
            }
        }
    }

    /// Follows the daemon's state until the app quits.
    func start() {
        let id = clientID
        // Off the main thread: the stream's reads block.
        Thread.detachNewThread { @Sendable [weak self] in self?.follow(clientID: id) }
    }

    /// Reads the stream on its own thread, and shows each change on the main
    /// queue, in order.
    nonisolated private func follow(clientID: String) {
        var startedDaemon = false
        var loadedLayout = false
        var state = SnapshotAssembler()
        while true {
            do {
                let conn = try DaemonConnection(socket: DaemonPaths.socket)
                if !loadedLayout {
                    nonisolated struct Layout: Codable {
                        var client_id: String?
                        var json: String = ""
                    }
                    var layout: Layout = try conn.call("layout", Layout(client_id: clientID))
                    if layout.json.isEmpty { // first start with an id: the one layout from before
                        layout = try conn.call("layout", Layout())
                    }
                    loadedLayout = true
                    DispatchQueue.main.async { self.onLayoutLoaded?(layout.json) }
                }
                // The daemon's stream: a snapshot, or after a dropped connection
                // only what was missed, then each change as it happens.
                try conn.subscribe(since: state.hasSnapshot ? state.rev : 0)
                while true {
                    var changed = state.apply(try conn.nextEvent())
                    while conn.hasLineWaiting { // changes that came together, shown together
                        changed = state.apply(try conn.nextEvent()) || changed
                    }
                    if changed, state.hasSnapshot { publish(try state.snapshot()) }
                }
            } catch {
                // Without acmd there's no daemon to start: say how to install it.
                let missing = DaemonPaths.acmdMissing()
                if !startedDaemon, missing == nil {
                    startedDaemon = true
                    Self.startDaemon()
                }
                DispatchQueue.main.async { self.problem = missing ?? error.localizedDescription }
                Thread.sleep(forTimeInterval: 1)
            }
        }
    }

    nonisolated func publish(_ snapshot: Snapshot) {
        // Only sessions acmd runs, oldest first: ids are time-ordered ULIDs.
        let hosted = snapshot.sessionsInGroups().filter { $0.kind == "hosted" }.sorted { $0.id < $1.id }
        let visible = hosted.filter { !$0.isArchived }
        let archived = hosted.filter(\.isArchived)
        DispatchQueue.main.async {
            self.problem = nil
            if visible != self.sessions {
                let was = Dictionary(self.sessions.map { ($0.id, $0.status) }, uniquingKeysWith: { a, _ in a })
                self.sessions = visible
                self.onListChanged?(Set(visible.map(\.id)))
                let moved = Set(visible.filter { was[$0.id] != nil && was[$0.id] != $0.status }.map(\.id))
                if !moved.isEmpty { self.onStatusChanged?(moved) }
            }
            let sets = Self.sets(of: visible, known: snapshot.sets ?? [])
            if sets != self.sets {
                self.sets = sets
                self.onSetsChanged?(sets)
            }
            if archived != self.archived { self.archived = archived }
            let jobs = snapshot.jobs ?? []
            if jobs != self.jobs { self.jobs = jobs }
            if snapshot.wake != self.wake { self.wake = snapshot.wake }
            if snapshot.web != self.web { self.web = snapshot.web }
            let all = snapshot.groups ?? []
            if all != self.allGroups { self.allGroups = all }
            let spaces = snapshot.workspaces ?? []
            if spaces != self.allWorkspaces { self.allWorkspaces = spaces }
            let live = spaces.filter { !$0.isArchived }
            if live != self.workspaces {
                self.workspaces = live
                if let key = self.selectedWorkspaceKey, !live.contains(where: { $0.key == key }) { self.selectedWorkspaceKey = nil }
            }
            let groups = all.filter { !$0.isArchived }
            if groups != self.groups {
                self.groups = groups
                self.options.keepFocus(among: groups)
                if let key = self.selectedGroupKey, !groups.contains(where: { $0.key == key }) { self.selectedGroupKey = nil }
            }
            if snapshot.remote != self.remote { self.remote = snapshot.remote }
            self.onRemote?(snapshot.remote)
            self.onTailscale?(snapshot.tailscale)
            let hosts = snapshot.remoteHosts ?? []
            if hosts != self.remoteHosts {
                self.remoteHosts = hosts
                self.onHostsChanged?()
            }
            if let settings = snapshot.settings, settings != HostSettings.shared.values { HostSettings.shared.values = settings }
            if let harnesses = snapshot.harnesses { HarnessList.shared.set(harnesses) }
            let health = snapshot.health ?? []
            if health != self.health {
                self.health = health
                self.onHealth?(health)
            }
            let dismissed = Set(snapshot.dismissed ?? [])
            if dismissed != self.dismissed { self.dismissed = dismissed }
            if snapshot.features != self.features { self.features = snapshot.features }
            if snapshot.update != self.update { self.update = snapshot.update }
            if snapshot.speech != SpeechController.shared.state { SpeechController.shared.apply(snapshot.speech) }
            if !self.healthArrived {
                self.healthArrived = true
                self.onFirstHealth?(health)
            }
            let queue = snapshot.inbox ?? []
            if queue != self.queue {
                self.queue = queue
                self.onInboxChanged?()
            }
            // Items from before this launch aren't news.
            if let news = self.news {
                let (fresh, next) = news.fresh(queue)
                if !fresh.isEmpty { self.onNewItems?(fresh) }
                self.news = next
            } else {
                self.news = InboxNews(queue)
            }
            self.markLookedAtSeen()
            self.onNotices?(snapshot.notices ?? [])
            self.showUnreadOnDock()
        }
    }

    /// Each set's listed sessions, in order, from the sessions that name it as
    /// their parent. A set with fewer than two listed is left out.
    static func sets(of sessions: [Session], known: [SessionSetEntity]) -> [String: [String]] {
        let ids = Set(known.map(\.id))
        var members: [String: [(order: Int, id: String)]] = [:]
        for session in sessions {
            guard let parent = session.parent, ids.contains(parent) else { continue }
            members[parent, default: []].append((session.order ?? 0, session.id))
        }
        return members.compactMapValues { list in
            list.count < 2 ? nil : list.sorted { ($0.order, $0.id) < ($1.order, $1.id) }.map(\.id)
        }
    }

    /// This app's id with the daemon, so it keeps a layout of its own. Made once.
    var clientID: String { ClientIdentity.id(defaults) }

    /// Makes sets in the daemon: the one-off move of sets from panes saved
    /// before it kept them. One that can't be made is left out.
    func createSets(_ sets: [(id: String, members: [String])]) {
        nonisolated struct Create: Encodable {
            let kind = "set.create"
            let set_id: String
            let targets: [Target]
        }
        guard !sets.isEmpty else { return }
        for set in sets {
            let create = Create(set_id: set.id, targets: set.members.map { Target(id: $0) })
            queued("mutate", { try $0.send("mutate", create) }) { result in
                if case .failure(let error) = result {
                    NSLog("couldn't move set %@ to the daemon: %@", set.id, error.localizedDescription)
                }
            }
        }
    }

    // MARK: Groups

    /// A change to groups, or to sessions within them: all on one host.
    nonisolated private struct GroupMutation: Encodable {
        let kind: String
        var host: String?
        var group_id: String?
        var text: String?
        var color: String?
        var targets: [Target]?
        var after: String?
        var before: String?
        var flag: Bool?
        var path: String?
        var parent_id: String?
        var workspace_id: String?

        init(kind: String, on host: String = "", group_id: String? = nil, text: String? = nil, color: String? = nil,
             targets: [Target]? = nil, after: String? = nil, before: String? = nil, flag: Bool? = nil, path: String? = nil,
             parent_id: String? = nil, workspace_id: String? = nil) {
            self.kind = kind
            self.host = host.isEmpty ? nil : host
            (self.group_id, self.text, self.color, self.targets, self.after, self.before) = (group_id, text, color, targets, after, before)
            self.flag = flag
            self.path = path
            self.parent_id = parent_id
            self.workspace_id = workspace_id?.nilIfEmpty
        }
    }

    private func mutateGroup(_ m: GroupMutation, failure: String) {
        run(failure: failure) { conn in
            try conn.send("mutate", m)
        } done: { _ in }
    }

    /// Makes a group, and moves sessions into it (with their sets). It's made
    /// on the sessions' host, which keeps its own groups; with none, on host.
    /// made gets the group once it's made.
    /// With a path, it's a folder there, made if it's missing.
    /// It goes in workspace (an id on its host): with none, the moved
    /// sessions' workspace, else the one you're in, else the host's default.
    func createGroup(_ name: String, path: String? = nil, moving ids: [String] = [], on host: String = "", workspace: String? = nil,
                     made: @escaping (SessionGroup) -> Void = { _ in }) {
        let moving = targets(ids)
        guard mayLeaveFanOuts(moving, to: nil) else { return }
        let host = moving.first?.host ?? host
        let space = workspace ?? ids.first.flatMap { session(id: $0)?.workspaceID }
            ?? contextWorkspace.flatMap { $0.host == host ? $0.id : nil }
        run(failure: path == nil ? "Couldn't make the group" : "Couldn't make the folder") { conn in
            let group: SessionGroup = try conn.call("mutate", GroupMutation(kind: "group.create", on: host, text: name, path: path,
                                                                            workspace_id: space))
            if !moving.isEmpty {
                try conn.send("mutate", GroupMutation(kind: "session.move", on: host, group_id: group.id, targets: moving))
            }
            return group
        } done: { group in made(group) }
    }

    /// Archives a group and its sessions; running ones stop.
    func archiveGroup(_ key: String) {
        guard let group = group(key: key) else { return }
        if selectedGroupKey == key { selectedGroupKey = nil }
        mutateGroup(GroupMutation(kind: "group.archive", on: group.host, group_id: group.id), failure: "Couldn't archive the group")
    }

    /// Brings an archived group back, and with sessions its sessions too, paused.
    /// Brings an archived group back, under name if it's given. When another
    /// group has taken its name, onUnarchiveClash asks for a new one.
    /// With into (a workspace's key), it comes back at that workspace's top.
    func unarchiveGroup(_ key: String, sessions: Bool, as name: String? = nil, into workspaceKey: String? = nil) {
        guard let group = allGroups.first(where: { $0.key == key }), group.isArchived else { return }
        let into = workspaceKey.flatMap { workspace(key: $0) }.flatMap { $0.host == group.host ? $0.id : nil }
        let m = GroupMutation(kind: "group.unarchive", on: group.host, group_id: group.id, text: name, flag: sessions ? true : nil,
                              workspace_id: into)
        queued("") { conn in try conn.send("mutate", m) } done: { result in
            guard case .failure(let error) = result else { return }
            if (error as? DaemonError)?.code == "conflict", let ask = self.onUnarchiveClash {
                let space = into.map { Workspace.key(group.host, $0) } ?? group.workspaceKey
                let taken = self.groups.filter { $0.host == group.host && $0.workspaceKey == space }.map(\.name)
                ask(group, sessions, SessionGroup.freeName(name ?? group.name, taken: taken))
            } else {
                self.problem = "Couldn't unarchive the group: \(error.localizedDescription)"
            }
        }
    }

    /// Asks for a new name for a group whose own is taken: the group, whether
    /// its sessions come back too, and a name that's free.
    var onUnarchiveClash: ((SessionGroup, Bool, String) -> Void)?

    /// The sessions a group's archive or delete takes: those in it and in the
    /// groups inside it.
    func members(ofGroup key: String) -> [Session] {
        let family = SidebarLayout.family(key, in: groups)
        return sessions.filter { $0.groupKey.map(family.contains) ?? false }
    }

    /// The groups marked in the sidebar, by key.
    var markedGroupKeys: [String] {
        markedIDs.compactMap(SidebarLayout.groupKey(cursor:)).sorted()
    }

    /// Puts a group inside parent (a group's key), or with nil at the top. With
    /// marked groups and sessions, they all go: the groups inside it (those
    /// that can), the sessions into it.
    func nestGroup(_ key: String, into parent: String?) {
        let target = parent.flatMap(group(key:))
        var keys = [key]
        if markedIDs.contains(SidebarLayout.headerID(key)) {
            keys = markedGroupKeys
            if let target {
                let ids = Array(markedIDs.filter { SidebarLayout.groupKey(cursor: $0) == nil })
                if !ids.isEmpty { moveSessions(ids, to: target.key) }
            }
        }
        for key in keys {
            guard let group = group(key: key) else { continue }
            if let target {
                guard SidebarLayout.parents(for: group, in: groups).contains(target) else { continue }
            } else if group.parent.isEmpty {
                continue
            }
            mutateGroup(GroupMutation(kind: "group.nest", on: group.host, group_id: group.id, parent_id: target?.id ?? ""),
                        failure: "Couldn't move the group")
        }
        clearMarks()
    }

    /// The groups below are named by key (SessionGroup.key): their id on their host.
    func renameGroup(_ key: String, to name: String) {
        guard let group = group(key: key) else { return }
        mutateGroup(GroupMutation(kind: "group.rename", on: group.host, group_id: group.id, text: name), failure: "Couldn't rename the group")
    }

    /// Makes a group a folder at path (made if it's missing), or with nil a group again.
    func setGroupPath(_ key: String, _ path: String?) {
        guard let group = group(key: key) else { return }
        mutateGroup(GroupMutation(kind: "group.path", on: group.host, group_id: group.id, path: path ?? ""),
                    failure: path == nil ? "Couldn't make it a group" : "Couldn't set the folder's path")
    }

    /// Sets a folder's worktree setup command; "" removes it.
    func setGroupSetup(_ key: String, _ command: String) {
        guard let group = group(key: key) else { return }
        mutateGroup(GroupMutation(kind: "group.setup", on: group.host, group_id: group.id, text: command),
                    failure: "Couldn't set the folder's setup command")
    }

    /// Sets a workspace's worktree setup command; "" removes it.
    func setWorkspaceSetup(_ w: Workspace, _ command: String) {
        sendWorkspace(WorkspaceMutation(kind: "workspace.setup", host: w.host.nilIfEmpty, workspace_id: w.id, text: command),
                      failure: "Couldn't set the workspace's setup command")
    }

    func setGroupColor(_ key: String, _ color: String) {
        guard let group = group(key: key) else { return }
        mutateGroup(GroupMutation(kind: "group.color", on: group.host, group_id: group.id, color: color), failure: "Couldn't change the group's colour")
    }

    // MARK: Mute

    /// Why the session is muted here (MuteList.Reason), or nil when it isn't.
    func muteReason(_ session: Session) -> MuteList.Reason? { muted.reason(session: session, groups: groups) }

    /// Why the group is muted here, or nil when it isn't.
    func muteReason(_ group: SessionGroup) -> MuteList.Reason? { muted.reason(group: group, groups: groups) }

    /// Whether the session with id is muted: it opens no popup and posts no banner.
    func isMuted(sessionID id: String) -> Bool { session(id: id).map { muteReason($0) != nil } ?? false }

    func setMuted(_ ids: [String], _ on: Bool) {
        var list = muted
        for id in ids { list.setSession(id, muted: on) }
        muted = list
    }

    func setGroupMuted(_ key: String, _ on: Bool) { muted.setGroup(key, muted: on) }

    /// Deletes a group, and archives its sessions: to keep one, move it out first.
    func deleteGroup(_ key: String) {
        guard let group = group(key: key) else { return }
        if selectedGroupKey == key { selectedGroupKey = nil }
        muted.setGroup(key, muted: false)
        mutateGroup(GroupMutation(kind: "group.delete", on: group.host, group_id: group.id), failure: "Couldn't delete the group")
    }

    /// Moves sessions to a group, or out of theirs when key is a host's no
    /// group (SidebarLayout.noGroupKey). A session in a set takes its set
    /// along. A session stays on its own host: only those on that host move.
    func moveSessions(_ ids: [String], to key: String) {
        let host: String
        let groupID: String?
        var space: String?
        if let noGroupHost = SidebarLayout.noGroupHost(key) {
            (host, groupID, space) = (noGroupHost, nil, SidebarLayout.noGroupWorkspace(key).nilIfEmpty)
        } else if let group = group(key: key) {
            (host, groupID) = (group.host, group.id)
        } else {
            return
        }
        let moving = targets(ids).filter { ($0.host ?? "") == host }
        guard !moving.isEmpty, mayLeaveFanOuts(moving, to: groupID.map { SessionGroup.key(host, $0) }) else { return }
        mutateGroup(GroupMutation(kind: "session.move", on: host, group_id: groupID, targets: moving, workspace_id: space),
                    failure: "Couldn't move the sessions")
    }

    /// Whether moving sessions to the group keyed to (nil: none) goes ahead:
    /// those leaving a fan-out are asked about first.
    private func mayLeaveFanOuts(_ moving: [Target], to key: String?) -> Bool {
        let leaving = sessions.filter { s in moving.contains { $0.id == s.id && ($0.host ?? "") == (s.host ?? "") } }
        return SidebarLayout.leavingFanOuts(leaving, to: key, groups: groups).allSatisfy { confirmLeavingFanOut?($0.sessions, $0.fanOut) ?? true }
    }

    /// Shows why something didn't work, as the store's own failures do.
    func report(_ problem: String) { self.problem = problem }

    /// Makes a fan-out and starts a session in it for each run (fanout.new).
    /// The first session is selected, and the runs that didn't start are the
    /// app's problem. done gets why nothing started, or nil.
    /// done gets the error, or nil and the fan-out's sessions to show side by
    /// side, in the order its prompt ran in them.
    func startFanOut(_ request: FanOutRequest, done: @escaping (String?, [String]) -> Void) { sendFanOut("fanout.new", request, done) }

    /// Runs a fan-out's prompt in more harnesses (fanout.add), as startFanOut.
    func addToFanOut(_ request: FanOutAddRequest, done: @escaping (String?, [String]) -> Void) { sendFanOut("fanout.add", request, done) }

    private func sendFanOut(_ op: String, _ body: some Encodable & Sendable, _ done: @escaping (String?, [String]) -> Void) {
        queued(op, { conn in
            let result: FanOutResult = try conn.call(op, body)
            return result
        }) { result in
            switch result {
            case .success(let answer):
                answer.sessions.forEach(self.adopt)
                if let first = answer.sessions.first { self.selectedID = first.id }
                if let failed = answer.failureText { self.problem = failed }
                done(nil, SidebarLayout.sideBySide(marked: [], selected: nil, group: answer.group, sessions: self.sessions, groups: self.groups))
            case .failure(let error):
                done(errorText(error), [])
            }
        }
    }

    /// Takes sessions out of their group: each to its own host's no group.
    func moveToNoGroup(_ ids: [String]) {
        for host in Set(targets(ids).map { $0.host ?? "" }) {
            moveSessions(ids, to: SidebarLayout.noGroupKey(host))
        }
    }

    /// Puts a group just before or just after another on its host.
    func moveGroup(_ key: String, before: String? = nil, after: String? = nil) {
        guard let group = group(key: key) else { return }
        let near = [before, after].compactMap { $0 }.compactMap { self.group(key: $0) }
        guard near.allSatisfy({ $0.host == group.host }) else { return }
        mutateGroup(GroupMutation(kind: "group.move", on: group.host, group_id: group.id,
                                  after: after.flatMap { self.group(key: $0)?.id }, before: before.flatMap { self.group(key: $0)?.id }),
                    failure: "Couldn't move the group")
    }

    /// Moves a group one place up or down among the groups you arranged on its host.
    func moveGroup(_ key: String, by step: Int) {
        guard let group = group(key: key) else { return }
        let ordered = SidebarLayout.orderedGroups(groups).filter { $0.host == group.host && $0.parent == group.parent }
        guard let at = ordered.firstIndex(where: { $0.key == key }) else { return }
        let to = at + step
        guard ordered.indices.contains(to) else { return }
        if step < 0 { moveGroup(key, before: ordered[to].key) } else { moveGroup(key, after: ordered[to].key) }
    }

    /// Carries out a drop in the sidebar.
    func perform(_ drop: SidebarDrop) {
        switch drop {
        case .moveSessions(let ids, let group):
            moveSessions(ids, to: group)
            clearMarks()
        case .moveGroup(let id, let before, let after):
            moveGroup(id, before: before, after: after)
        case .moveGroupToWorkspace(let id, let workspace):
            moveGroup(id, toWorkspace: workspace)
        }
    }

    /// Takes a session out of its set. It keeps running, on its own.
    func removeFromSet(_ id: String) { mutate("set.remove", id, failure: "Couldn't move the session out of its set") }

    /// The daemon takes a single-instance lock, so a spare start is harmless.
    /// It runs through a shell so it outlives the app.
    nonisolated private static func startDaemon() {
        let process = Process()
        // The only thing passed in is our own binary, as a quoted $0.
        process.executableURL = URL(fileURLWithPath: "/bin/sh")
        process.arguments = ["-c", "nohup \"$0\" daemon >/dev/null 2>&1 &", DaemonPaths.acmd]
        try? process.run()
    }

    /// Starts a new session in a folder, in a harness or a terminal. It's
    /// selected, unless placed puts it somewhere itself.
    /// remote makes it a Remote session or not; nil, as from ⌘N, is the config's
    /// `new_sessions_remote`.
    /// setWith puts it in a set with that session, for a split.
    /// group is the id of the group it goes in; nil is no group.
    /// workspace is the id of the workspace it goes in when it's in no group.
    /// worktree starts it in a new git worktree, on branch acmd/<worktree>:
    /// "" is named after the session. nil: none.
    func newSession(harness: Harness, in folder: String, remote: Bool? = nil, setWith: String? = nil, group: String? = nil,
                    workspace: String? = nil, worktree: String? = nil, mute: Bool = false, placed: ((Session) -> Void)? = nil) {
        nonisolated struct New: Encodable {
            let cwd: String
            let harness_id: String
            let harness_kind: String
            let remote: Bool?
            let set_with: String?
            let group_id: String?
            let workspace_id: String?
            var worktree: Bool?
            var branch: String?
        }
        let (id, kind) = harness.request
        let space = workspace?.nilIfEmpty
        run(failure: "Couldn't start the session") { conn in
            let session: Session = try conn.call("new", New(cwd: folder, harness_id: id, harness_kind: kind, remote: remote, set_with: setWith,
                                                            group_id: group, workspace_id: space, worktree: worktree.map { _ in true },
                                                            branch: worktree?.nilIfEmpty))
            return session
        } done: { session in
            self.adopt(session)
            if mute { self.setMuted([session.id], true) }
            if let placed {
                placed(session)
            } else {
                self.selectedID = session.id
            }
        }
    }

    /// Takes over from a session: into, a session you have, or a new one in
    /// harness, started in from's folder beside it. Both are on from's host.
    /// The taker is told to read from's transcript, sum it up, and ask before
    /// it carries on. It's shown once it's started.
    func takeOver(from: Session, into: Session? = nil, harness: Harness? = nil) {
        nonisolated struct TakeOver: Encodable {
            let host: String?
            let from: String
            let into: String?
            let harness_id: String?
            let harness_kind: String?
        }
        let request = TakeOver(host: from.hostName.nilIfEmpty, from: from.id, into: into?.id,
                               harness_id: harness?.request.id.nilIfEmpty, harness_kind: harness?.request.kind.nilIfEmpty)
        run(failure: "Couldn't take over from \(from.displayName)") { conn in
            let session: Session = try conn.call("session.takeover", request)
            return session
        } done: { session in
            // A host's session comes in its tree; this Mac's is listed now.
            if !from.isOnHost { self.adopt(session) }
            self.selectedID = session.id
        }
    }

    /// Lists a session the daemon just made, before its next snapshot does.
    func adopt(_ session: Session) {
        if !sessions.contains(where: { $0.id == session.id }) { sessions.append(session) }
    }

    /// Shows a session, listing it first if it's new here.
    func focus(_ session: Session) {
        adopt(session)
        show(session.id)
    }

    // MARK: Remote

    /// Turns Remote on or off for this Mac's sessions: clients of its Hosting
    /// may see and use a Remote session. Sessions added from a host are skipped.
    func setRemote(_ targets: [Session], _ on: Bool) {
        let ids = targets.filter { $0.can(.setRemote) }.map(\.id)
        mutateMany("session.remote", ids, flag: on, failure: on ? "Couldn't make Remote" : "Couldn't turn Remote off for")
    }

    /// Starts a session on a host, then shows it here. done gets why it couldn't,
    /// if it couldn't; without done, that shows as the app's problem.
    /// setWith puts it in a set with that session from the same host, and placed
    /// then puts it in the panes instead of selecting it: a split.
    func newRemoteSession(host: String, dir: String, harness: Harness?, setWith: String? = nil, group: String? = nil,
                          workspace: String? = nil, worktree: String? = nil, mute: Bool = false, placed: ((Session) -> Void)? = nil,
                          done: ((String?) -> Void)? = nil) {
        remoteClient.newSession(host: host, dir: dir, harness: harness?.request, setWith: setWith, group: group,
                                workspace: workspace, worktree: worktree) { [weak self] result in
            switch result {
            case .success(let session):
                if mute { self?.setMuted([session.id], true) }
                if let placed {
                    self?.adopt(session)
                    placed(session)
                } else {
                    self?.focus(session)
                }
                done?(nil)
            case .failure(let failure):
                if let done { done(errorText(failure)) } else { self?.problem = "Couldn't start the session on \(host): \(errorText(failure))" }
            }
        }
    }

    /// Opens a folder or file in the editor chosen in Settings, through the
    /// daemon: done gets why it couldn't, or nil.
    func openInEditor(_ request: EditorOpen, done: @escaping (String?) -> Void) {
        let data = (try? JSONEncoder().encode(request)) ?? Data()
        mutations.call("editor.open", data) { result in
            if case .failure(let error) = result { done(errorText(error)) } else { done(nil) }
        }
    }

    /// Resumes a stopped session.
    func resume(_ id: String, done: @escaping () -> Void) {
        nonisolated struct Mutation: Encodable {
            let kind: String
            let targets: [Target]
        }
        let target = targets([id])
        run(failure: "Couldn't resume the session") { conn in
            let session: Session = try conn.call("resume", Mutation(kind: "", targets: target))
            return session
        } done: { _ in
            done()
        }
    }

    /// Keeps the pane layout in the daemon, so it comes back after a restart.
    func saveLayout(_ json: String) {
        nonisolated struct Layout: Encodable {
            let client_id: String
            let json: String
        }
        let id = clientID
        run(failure: "Couldn't save the layout") { conn in
            try conn.send("layout.set", Layout(client_id: id, json: json))
        } done: { _ in }
    }

    /// Lists what can be resumed, here and on the Remote hosts: the stopped and
    /// archived sessions, and the agents' own sessions acmd doesn't have. done gets
    /// the hosts that didn't answer, and an error message when it failed.
    func loadResumable(done: @escaping ([Session], [String], String?) -> Void) {
        nonisolated struct Filter: Encodable {
            let resumable = true
            let archived = true
        }
        nonisolated struct Request: Encodable {
            let filter = Filter()
            let limit: Int
            let cursor: String?
        }
        nonisolated struct ListPage: Decodable {
            var items: [Session] = []
            var next_cursor = ""
            var unreached: [String]?
        }
        queued("session.list", { conn -> ([Session], [String]) in
            var list: [Session] = []
            var unreached: [String] = []
            var cursor = ""
            repeat { // all of them, for the window's search
                let page: ListPage = try conn.call("session.list", Request(limit: Page<Session>.max, cursor: cursor.isEmpty ? nil : cursor))
                list += page.items
                unreached = page.unreached ?? unreached
                cursor = page.items.isEmpty ? "" : page.next_cursor
            } while !cursor.isEmpty
            return (list, unreached)
        }) { result in
            switch result {
            case .success(let (list, unreached)): done(list, unreached, nil)
            case .failure(let error): done([], [], error.localizedDescription)
            }
        }
    }

    /// Resumes what the Resume window picked, on the machine it's on, and selects it:
    /// a stopped session as itself, anything else by its agent id (which brings an
    /// archived one back, and makes an acmd session for one acmd didn't have).
    func resume(_ target: ResumeTarget) {
        nonisolated struct Resume: Encodable {
            let kind = ""
            let targets: [Target]
        }
        nonisolated struct New: Encodable {
            let cwd = ""
            let harness_id: String
            let harness_kind: String
            let resume: String
        }
        nonisolated struct RemoteNew: Encodable {
            let host: String
            let dir = ""
            let harness_id: String
            let harness_kind: String
            let resume: String
        }
        run(failure: "Couldn't resume the session") { conn in
            if target.byID {
                let session: Session = try conn.call("resume", Resume(targets: [Target(host: target.host, id: target.sessionID)]))
                return session
            }
            if target.host.isEmpty {
                let session: Session = try conn.call("new", New(harness_id: target.harnessID, harness_kind: target.harnessKind, resume: target.agentID))
                return session
            }
            let session: Session = try conn.call("remote.new", RemoteNew(host: target.host, harness_id: target.harnessID,
                                                                         harness_kind: target.harnessKind, resume: target.agentID))
            return session
        } done: { session in
            // A host's session comes in its tree; this Mac's is added now.
            if target.host.isEmpty, !self.sessions.contains(session) { self.sessions.append(session) }
            if self.selectedID == session.id, let shown = self.sessions.first(where: { $0.id == session.id }) {
                self.onSelect?(shown)
            } else {
                self.selectedID = session.id
            }
        }
    }

    /// Ends a session. An agent can be unarchived later; a terminal can't.
    func archive(_ id: String) { mutate("session.archive", id, failure: "Couldn't archive the session") }

    /// Lists an archived agent again, in its group and workspace, brought back
    /// if they're archived. With into (a workspace's key), it comes back in
    /// that workspace's No group instead. It starts when it's activated.
    func unarchive(_ id: String, into workspaceKey: String? = nil) {
        guard let workspaceKey, let w = workspace(key: workspaceKey), let session = session(id: id), session.hostName == w.host else {
            return mutate("session.unarchive", id, failure: "Couldn't unarchive the session")
        }
        sendWorkspace(WorkspaceMutation(kind: "session.unarchive", host: w.host.nilIfEmpty, workspace_id: w.id, targets: targets([id])),
                      failure: "Couldn't unarchive the session")
    }

    /// Deletes an archived session for good, and its group if that's archived
    /// and left empty. An agent's conversation is kept.
    func purge(_ id: String) { mutateMany("session.purge", [id], failure: "Couldn't delete") }

    /// What Clear Archive deletes.
    var clearable: (sessions: [Session], groups: [SessionGroup]) {
        SidebarLayout.clearable(sessions: sessions + archived, groups: allGroups)
    }

    /// The archived workspaces Clear Archive deletes too.
    var clearableWorkspaces: [Workspace] { SidebarLayout.clearableWorkspaces(allWorkspaces) }

    /// Deletes this Mac's archived sessions, empty archived groups and archived
    /// workspaces for good. A workspace with something in it goes with the
    /// last of it, by the daemon; an empty one is purged here.
    func clearArchive() {
        let clear = clearable
        mutateMany("session.purge", clear.sessions.map(\.id), failure: "Couldn't delete")
        for group in clear.groups {
            mutateGroup(GroupMutation(kind: "group.delete", on: group.host, group_id: group.id), failure: "Couldn't delete the group")
        }
        let used = Set((sessions + archived).map(\.workspaceKey) + allGroups.map(\.workspaceKey))
        for w in clearableWorkspaces where !used.contains(w.key) {
            sendWorkspace(WorkspaceMutation(kind: "workspace.purge", workspace_id: w.id), failure: "Couldn't delete the workspace")
        }
    }

    /// One change to many sessions: the daemon answers for each, and what didn't
    /// change is said, with why.
    private func mutateMany(_ kind: String, _ ids: [String], text: String? = nil, flag: Bool? = nil, failure: String) {
        guard !ids.isEmpty else { return }
        nonisolated struct Many: Encodable {
            let kind: String
            let targets: [Target]
            var text: String?
            var flag: Bool?
        }
        let data = (try? JSONEncoder().encode(Many(kind: kind, targets: targets(ids), text: text, flag: flag))) ?? Data()
        mutations.call("mutate", data) { [weak self] result in
            switch result {
            case .success(let reply):
                let results = (try? JSONDecoder().decode(BatchResults.self, from: reply)) ?? BatchResults()
                if let why = results.problem(failure) ?? results.note { self?.problem = why }
            case .failure(let error):
                self?.problem = "\(failure) the sessions: \(errorText(error))"
            }
        }
    }

    /// One change to one session: an error says why it didn't happen.
    private func mutate(_ kind: String, _ id: String, failure: String) {
        let target = targets([id])
        run(failure: failure) { conn in
            try conn.send("mutate", Mutation(kind: kind, targets: target))
        } done: { _ in }
    }

    // MARK: Scheduled jobs

    nonisolated private struct JobRef: Encodable {
        var id = ""
        var paused = false
    }

    /// Checks a job without saving it: its schedule read back, its next runs and
    /// what's wrong. done gets nil when the daemon can't be reached.
    func checkJob(_ job: Job, done: @escaping (JobCheck?) -> Void) {
        guard let input = try? JSONEncoder().encode(job) else { return done(nil) }
        queued("job.check", { try $0.raw("job.check", input) }) { result in
            done((try? result.get()).flatMap { try? JSONDecoder().decode(JobCheck.self, from: $0) })
        }
    }

    /// Saves a job, new or edited. done gets the saved job, or why it wasn't saved.
    func saveJob(_ job: Job, done: @escaping (Result<Job, Error>) -> Void) {
        let input: Data
        do {
            input = try JSONEncoder().encode(job)
        } catch {
            return done(.failure(error))
        }
        jobCalls.call("job.save", input) { reply in
            let result = reply.flatMap { data in Result { try JSONDecoder().decode(Job.self, from: data) } }
            if case .success(let saved) = result {
                if let i = self.jobs.firstIndex(where: { $0.id == saved.id }) {
                    self.jobs[i] = saved
                } else {
                    self.jobs.append(saved)
                }
            }
            done(result)
        }
    }

    func deleteJob(_ id: String) {
        jobs.removeAll { $0.id == id }
        run(failure: "Couldn't delete the job") { conn in
            try conn.send("job.delete", JobRef(id: id))
        } done: { _ in }
    }

    func setJobPaused(_ id: String, _ paused: Bool) {
        if let i = jobs.firstIndex(where: { $0.id == id }) { jobs[i].paused = paused }
        run(failure: paused ? "Couldn't pause the job" : "Couldn't resume the job") { conn in
            try conn.send("job.pause", JobRef(id: id, paused: paused))
        } done: { _ in }
    }

    /// Runs a job now. done gets its run, or why it couldn't start.
    func runJob(_ id: String, done: @escaping (Result<JobRun, Error>) -> Void) {
        queued("job.run", { try $0.call("job.run", JobRef(id: id)) as JobRun }) { done($0) }
    }

    /// A job's runs, newest first.
    func loadJobRuns(_ id: String, done: @escaping ([JobRun]) -> Void) {
        nonisolated struct Runs: Encodable {
            let id: String
            let limit: Int
        }
        // A job keeps 100 runs at most: one page has them all.
        run(failure: "Couldn't read the job's runs") { conn -> [JobRun] in
            let page: Page<JobRun> = try conn.call("job.runs", Runs(id: id, limit: Page<JobRun>.max))
            return page.items
        } done: { done($0) }
    }

    /// The settings a harness takes for scheduled runs (its kind's).
    func loadAgentSettings(harness: Harness, done: @escaping ([AgentSetting]) -> Void) {
        nonisolated struct Ref: Encodable { let id: String; let kind: String }
        run(failure: "Couldn't read the harness's settings") { conn -> [AgentSetting] in
            try conn.call("harness.settings", Ref(id: harness.harnessID, kind: harness.kind))
        } done: { done($0) }
    }

    private func run<T: Sendable>(
        failure: String,
        _ work: @escaping @Sendable (DaemonConnection) throws -> T,
        done: @escaping (T) -> Void
    ) {
        queued("", work) { result in
            switch result {
            case .success(let value): done(value)
            case .failure(let error): self.problem = "\(failure): \(error.localizedDescription)"
            }
        }
    }
}

/// What a change to many sessions did, one result each (internal/ipc.Results).
nonisolated struct BatchResults: Decodable, Equatable {
    nonisolated struct Result: Decodable, Equatable {
        let id: String
        let ok: Bool
        var code: String?
        var error: String?
        /// Something to know about a change that was made, such as a deleted
        /// session's worktree that stayed because it has changes.
        var note: String?
    }

    var results: [Result] = []

    enum CodingKeys: String, CodingKey { case results }

    init(results: [Result] = []) { self.results = results }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        results = try c.decodeIfPresent([Result].self, forKey: .results) ?? []
    }

    /// "Couldn't archive 1 of 5 sessions: studio can't be reached", or nil when all did.
    func problem(_ failure: String) -> String? {
        let failed = results.filter { !$0.ok }
        guard let first = failed.first else { return nil }
        let what = results.count == 1 ? "the session" : "\(failed.count) of \(results.count) sessions"
        return "\(failure) \(what): \(first.error ?? first.code ?? "it failed")"
    }

    /// The first note of a change that was made, or nil.
    var note: String? { results.compactMap { $0.note?.nilIfEmpty }.first }
}
