import Foundation
import Testing

@testable import AgentCommand

// Workspaces: the top level, above groups and folders. The daemon says what's
// in each; which one the sidebar shows, and what's collapsed, is the app's.

private func session(_ id: String, workspace: String? = nil, group: String? = nil, status: String = "done",
                     cwd: String = "/tmp") throws -> Session {
    var s = try makeSession(id: id, cwd: cwd, status: status)
    s.workspaceID = workspace
    s.groupID = group
    return s
}

private let mac = Workspace(id: "local", name: "mac", order: 10)
private let work = Workspace(id: "w2", name: "Work", description: "Client work", path: "/w/work",
                             links: [WorkspaceLink(name: "Docs", url: "https://example.com/docs")], order: 20)
private let old = Workspace(id: "w3", name: "Old", order: 30, archivedAt: "2026-11-30T00:00:00Z")
private let studio = Workspace(id: "local", name: "studio", order: 10, host: "studio")
private let spaces = [work, mac, old, studio]

private let groups = [
    SessionGroup(id: "api", name: "api", order: 10, workspaceID: "local"),
    SessionGroup(id: "client", name: "client", order: 10, workspaceID: "w2"),
]

/// Rows as "<workspace> [group] id", for reading at a glance.
private func render(_ rows: [SidebarRow]) -> String {
    rows.map { row in
        switch row {
        case .workspace(let h): "<\(h.workspace.title)\(h.collapsed ? "+" : "") \(h.count)>"
        case .header(let h): "[\(h.group.name)]"
        case .noGroup(let h): "[\(h.title)]"
        case .session(let s, _, _, _): s.id
        }
    }.joined(separator: " ")
}

@Test func aWorkspaceIsNamedForWhereItIs() throws {
    #expect(mac.title == "mac (local)" && mac.isDefault)
    #expect(studio.title == "studio (remote)" && studio.symbol == "network")
    #expect(Workspace(id: "w9", name: "Work", host: "studio").title == "Work · studio")
    #expect(work.title == "Work" && !work.isDefault && work.shownPath == "/w/work")
    #expect(old.isArchived && !work.isArchived)
    let decoded = try JSONDecoder().decode(Workspace.self, from: Data(#"""
        {"id":"w2","type":"workspace","name":"Work","path":"/w","links":[{"url":"https://x.dev"},{"name":"Repo","url":"https://y.dev"}],"order":20}
        """#.utf8))
    #expect(decoded.links.map(\.title) == ["https://x.dev", "Repo"] && !decoded.isDefault && decoded.host.isEmpty)
    // A session or group from a host from before workspaces is in its default.
    #expect(try session("a").workspaceKey == mac.key)
    #expect(SessionGroup(id: "g", name: "g").workspaceKey == mac.key)
    #expect(SessionGroup(id: "g", name: "g", host: "studio").workspaceKey == studio.key)
}

@Test func allWorkspacesShowsEachUnderItsHeader() throws {
    let sessions = try [session("a", workspace: "local", group: "api"), session("b", workspace: "local"),
                        session("c", workspace: "w2", group: "client"), session("d", workspace: "w2")]
    let rows = SidebarLayout.workspaceRows(sessions: sessions, groups: groups, workspaces: spaces, sets: [], options: SidebarOptions())
    // This Mac's first, in order; an archived one isn't listed; an empty one is, to drop into.
    #expect(render(rows) == "<mac (local) 2> [api] a [No group] b <Work 2> [client] c [No group] d <studio (remote) 0>")
    #expect(SidebarLayout.cursorIDs(rows).allSatisfy { !$0.hasPrefix("workspace:") }, "the cursor passes a workspace's header by")
    let lines = rows.compactMap { row -> NoGroupHeader? in if case .noGroup(let h) = row { return h } else { return nil } }
    #expect(lines.map(\.dropKey) == [SidebarLayout.noGroupKey("", workspace: "local"), SidebarLayout.noGroupKey("", workspace: "w2")])
    #expect(lines.allSatisfy { $0.title == "No group" }, "under its workspace, No group doesn't name the host")
    // A level in from its workspace's header.
    let depths = rows.compactMap { row -> Int? in
        switch row {
        case .header(let h): h.depth
        case .noGroup(let h): h.depth
        case .session(_, _, let depth, _): depth
        case .workspace: nil
        }
    }
    #expect(depths == [1, 2, 1, 1, 1, 2, 1, 1], "group, its session, No group, its session; twice")

    // Collapsed, only its header; filtering leaves out what has nothing listed.
    var options = SidebarOptions()
    options.toggleCollapsed(workspace: work.key)
    #expect(render(SidebarLayout.workspaceRows(sessions: sessions, groups: groups, workspaces: spaces, sets: [], options: options))
        == "<mac (local) 2> [api] a [No group] b <Work+ 2> <studio (remote) 0>")
    #expect(render(SidebarLayout.workspaceRows(sessions: [try session("d", workspace: "w2")], groups: groups, workspaces: spaces, sets: [],
                                               options: SidebarOptions(), filtering: true)) == "<Work 1> [No group] d")
    // In list view, one list.
    options.mode = .list
    #expect(render(SidebarLayout.workspaceRows(sessions: sessions, groups: groups, workspaces: spaces, sets: [], options: options)) == "a b c d")
    // What names a workspace that isn't known comes last.
    let lost = try session("e", workspace: "gone")
    #expect(render(SidebarLayout.workspaceRows(sessions: [lost], groups: [], workspaces: [mac], sets: [], options: SidebarOptions()))
        == "<mac (local) 0> e")
}

@Test func theArchivedSectionKeepsEachWorkspace() throws {
    let archived = try [session("a", workspace: "w2", group: "client", status: "archived"), session("b", workspace: "local", status: "archived")]
    let blocks = SidebarLayout.archivedBlocks(sessions: archived, groups: groups, workspaces: spaces)
    // Each workspace with something archived, and an archived one even empty.
    #expect(blocks.map { $0.workspace?.name } == ["mac", "Work", "Old"])
    #expect(blocks[1].sections.map { $0.group?.name } == ["client"] && blocks[1].sections[0].sessions.map(\.id) == ["a"])
    #expect(blocks[2].sections.isEmpty)
    #expect(SidebarLayout.clearableWorkspaces(spaces).map(\.id) == ["w3"], "this Mac's archived ones, never the default")
}

@Test func dropsOntoAWorkspaceMoveIntoIt() throws {
    let header = SidebarLayout.workspaceDropKey(work.key)
    #expect(SidebarDrop.action(items: [SidebarDrop.sessionItem("a")], onto: header, groups: groups, workspaces: spaces)
        == .moveSessions(["a"], to: SidebarLayout.noGroupKey("", workspace: "w2")))
    #expect(SidebarDrop.action(items: [SidebarDrop.groupItem("api")], onto: header, groups: groups, workspaces: spaces)
        == .moveGroupToWorkspace("api", workspace: work.key))
    #expect(SidebarDrop.action(items: [SidebarDrop.groupItem("client")], onto: header, groups: groups, workspaces: spaces) == nil,
            "a top-level group already there")
    // On another workspace's No group line: to that workspace.
    #expect(SidebarDrop.action(items: [SidebarDrop.groupItem("api")], onto: SidebarLayout.noGroupKey("", workspace: "w2"), groups: groups)
        == .moveGroupToWorkspace("api", workspace: work.key))
    // Groups reorder only among their own workspace's.
    #expect(SidebarDrop.action(items: [SidebarDrop.groupItem("api")], onto: "client", groups: groups) == nil)
    #expect(SidebarLayout.noGroupHost(SidebarLayout.noGroupKey("studio", workspace: "w9")) == "studio")
    #expect(SidebarLayout.noGroupWorkspace(SidebarLayout.noGroupKey("studio", workspace: "w9")) == "w9")
    #expect(SidebarLayout.noGroupWorkspace(SidebarLayout.noGroupKey("studio")) == "")
}

@Test func whatMovesWhereStaysInItsWorkspaceOrHost() throws {
    let kid = SessionGroup(id: "kid", name: "kid", parent: "client", workspaceID: "w2")
    let all = groups + [kid]
    #expect(SidebarLayout.parents(for: SessionGroup(id: "x", name: "x", workspaceID: "local"), in: all).map(\.id) == ["api"],
            "a parent in its own workspace only")
    #expect(SidebarLayout.workspaces(for: groups[0], in: spaces).map(\.id) == ["w2"])
    #expect(SidebarLayout.workspaces(for: kid, in: spaces).map(\.id) == ["local", "w2"], "a group inside another can go to its own's top")
    let loose = try session("b", workspace: "local")
    #expect(SidebarLayout.workspaces(for: loose, in: spaces, groups: groups).map(\.id) == ["w2"])
}

@Test func newSessionsFallBackToTheirWorkspacesPath() throws {
    // Nothing selected, in Work: its path, made again by the daemon if it's gone.
    let place = SidebarLayout.newSessionPlace(selectedGroup: nil, selected: nil, focused: nil, groups: groups, sessions: [],
                                              workspaces: spaces, workspace: work)
    #expect(place.workspace == "w2" && place.path == "/w/work" && place.group == nil)
    #expect(place.folder { _ in false } == "/w/work")
    // A group in it with no path or sessions: the workspace's path too.
    let inGroup = SidebarLayout.newSessionPlace(selectedGroup: "client", selected: nil, focused: nil, groups: groups, sessions: [],
                                                workspaces: spaces, workspace: nil)
    #expect(inGroup.workspace == "w2" && inGroup.path == "/w/work" && inGroup.group?.id == "client")
    // A selected session: its folder, in its workspace.
    let selected = try session("a", workspace: "local", cwd: "/w/a")
    let fromSession = SidebarLayout.newSessionPlace(selectedGroup: nil, selected: selected, focused: nil, groups: groups, sessions: [],
                                                    workspaces: spaces, workspace: work)
    #expect(fromSession.workspace == "local" && fromSession.path == "/w/a")
    // A virtual workspace asks.
    let virtual = SidebarLayout.newSessionPlace(selectedGroup: nil, selected: nil, focused: nil, groups: [], sessions: [],
                                                workspaces: spaces, workspace: mac)
    #expect(virtual.path == nil && virtual.workspace == "local")
}

@Test func theSidebarsOptionsFromBeforeWorkspacesStillLoad() throws {
    let defaults = try #require(UserDefaults(suiteName: "ws-\(UUID())"))
    defaults.set(Data(#"{"mode":"groups","sort":"name","descending":false,"collapsed":["api"]}"#.utf8), forKey: SidebarOptions.key)
    let loaded = SidebarOptions.load(defaults)
    #expect(loaded.sort == .name && loaded.collapsed == ["api"] && loaded.workspace == nil && !loaded.isCollapsed(workspace: "w2"))
    var options = loaded
    options.workspace = work.key
    options.toggleCollapsed(workspace: work.key)
    options.save(defaults)
    let again = SidebarOptions.load(defaults)
    #expect(again.workspace == work.key && again.isCollapsed(workspace: work.key))
}

@Test func theFormChecksAWorkspaceAsTheDaemonDoes() {
    var draft = WorkspaceDraft()
    #expect(draft.problem == "Give it a name.")
    draft.name = "Work"
    draft.addLink()
    #expect(draft.problem == nil && draft.cleanLinks.isEmpty, "an empty link is left out")
    draft.links[0] = WorkspaceLink(name: "Docs", url: "")
    #expect(draft.problem == "The link Docs has no URL.")
    draft.links[0].url = "example.com"
    #expect(draft.problem?.contains("isn't a URL") == true)
    draft.links[0].url = " https://example.com/docs "
    #expect(draft.problem == nil && draft.cleanLinks == [WorkspaceLink(name: "Docs", url: "https://example.com/docs")])
    draft.removeLink(at: 0)
    draft.removeLink(at: 3)
    #expect(draft.links.isEmpty)
    #expect(WorkspaceDraft(work) == WorkspaceDraft(name: "Work", description: "Client work", path: "/w/work", links: work.links))
    var withSetup = work
    withSetup.worktreeSetup = "npm ci"
    var edited = WorkspaceDraft(withSetup)
    #expect(edited.worktreeSetup == "npm ci")
    edited.worktreeSetup = "  make deps \n"
    #expect(edited.cleanSetup == "make deps")
}

@Test func thePaletteShowsAndMovesBetweenWorkspaces() throws {
    var state = PaletteState(workspaces: spaces, shownWorkspace: work)
    let titles = Palette.workspaceCommands(state).map(\.title)
    #expect(titles == ["Show all workspaces", "Show mac (local)", "Show studio (remote)", "New workspace…", "Open Docs", "Edit Work…",
                       "Archive workspace Work…"])
    state.shownWorkspace = mac
    #expect(!Palette.workspaceCommands(state).map(\.title).contains { $0.hasPrefix("Archive") }, "the default can't be archived")
    let a = try session("a", workspace: "local")
    state.groups = groups
    #expect(Palette.workspaceEntries([a], section: "s", state: state).map(\.title) == ["Move to workspace Work"])
    state.group = groups[0]
    #expect(Palette.groupCommands(state).map(\.title).contains("Move api to workspace Work"))
    let prompt = Palette.workspaceArchivePrompt(work, groups: 2, sessions: [try session("x", status: "busy")])
    #expect(prompt.title == "Archive Work and its 2 groups and its 1 session?" && prompt.note.contains("1 running session will be stopped."))
    #expect(Palette.clearArchivePrompt(sessions: 2, groups: 1, workspaces: 1).title
        == "Delete 2 archived sessions, 1 empty archived group and 1 archived workspace for good?")
}

// The store, with workspaces' changes going to a fake daemon.
@MainActor
private func storeWithWorkspaces() throws -> (SessionStore, FakeCalls) {
    try isolateFromTheRealDaemon()
    let store = SessionStore()
    store.defaults = try #require(UserDefaults(suiteName: "ws-store-\(UUID())"))
    store.options = SidebarOptions()
    let fake = FakeCalls()
    store.mutations = fake
    store.workspaces = [mac, work, studio]
    store.groups = groups
    store.sessions = try [session("a", workspace: "local", group: "api"), session("b", workspace: "w2")]
    return (store, fake)
}

@MainActor @Test func theStoreShowsOneWorkspaceOrAll() throws {
    let (store, _) = try storeWithWorkspaces()
    #expect(store.shownWorkspace == nil && render(store.sidebarRows).hasPrefix("<mac (local) 1>"))
    store.showWorkspace(work.key)
    #expect(store.shownWorkspace == work && render(store.sidebarRows) == "[client] [No group] b", "one workspace looks as the sidebar did before")
    store.showNextWorkspace(1)
    #expect(store.shownWorkspace == studio)
    store.showNextWorkspace(1)
    #expect(store.shownWorkspace == nil, "after the last, all of them")
    store.showNextWorkspace(-1)
    #expect(store.shownWorkspace == studio)
    // A workspace that's gone shows them all.
    store.workspaces = [mac]
    #expect(store.shownWorkspace == nil)
    // A clicked header is where new things go.
    store.workspaces = [mac, work]
    store.selectWorkspace(work.key)
    #expect(store.contextWorkspace == work && store.newSessionPlace.workspace == "w2")
    store.selectedID = "a"
    #expect(store.contextWorkspace == nil, "selecting a session leaves the header")
}

@MainActor @Test func workspaceChangesGoToTheDaemon() throws {
    let (store, fake) = try storeWithWorkspaces()
    fake.replies["mutate"] = ["id": "w9", "type": "workspace", "name": "New"]
    var made: Workspace?
    store.createWorkspace("New", description: "d", path: "/w/new", links: [WorkspaceLink(url: "https://x.dev")]) { made = $0 }
    #expect(made?.id == "w9")
    let create = try #require(fake.asked.last?.input)
    #expect(create["kind"] as? String == "workspace.create" && create["text"] as? String == "New" && create["path"] as? String == "/w/new")
    #expect((create["links"] as? [[String: Any]])?.first?["url"] as? String == "https://x.dev" && create["host"] == nil)

    store.editWorkspace(work.key, name: "Clients", description: "", path: "", links: [])
    #expect(fake.asked.last?.input["kind"] as? String == "workspace.edit" && fake.asked.last?.input["workspace_id"] as? String == "w2")
    store.showWorkspace(work.key)
    store.archiveWorkspace(work.key)
    #expect(fake.asked.last?.input["kind"] as? String == "workspace.archive" && store.shownWorkspace == nil,
            "archiving the one shown shows them all")
    let before = fake.asked.count
    store.archiveWorkspace(mac.key)
    #expect(fake.asked.count == before, "the default can't be archived")
    store.moveWorkspace(work.key, by: -1)
    #expect(fake.asked.last?.input["kind"] as? String == "workspace.move" && fake.asked.last?.input["before"] as? String == "local")
    store.moveGroup("api", toWorkspace: work.key)
    #expect(fake.asked.last?.input["kind"] as? String == "group.workspace" && fake.asked.last?.input["group_id"] as? String == "api")
    store.moveGroup("api", toWorkspace: studio.key)
    #expect(fake.asked.last?.input["kind"] as? String == "group.workspace" && fake.asked.last?.input["workspace_id"] as? String == "w2",
            "never to another host's")
}

@MainActor @Test func unarchivingIntoAWorkspaceAsksForANameWhenItsTaken() async throws {
    let (store, fake) = try storeWithWorkspaces()
    let snapshot: [String: Any] = [
        "sessions": [["id": "z", "name": "z", "cwd": "/tmp", "status": "archived", "kind": "hosted", "workspace_id": "w3",
                      "capabilities": ["unarchive", "purge"]]],
        "groups": [] as [Any],
        "workspaces": [["id": "local", "name": "mac", "default": true, "order": 10], ["id": "w2", "name": "Work", "order": 20],
                       ["id": "w3", "name": "Old", "order": 30, "archived_at": "2026-11-30T00:00:00Z"]],
    ]
    store.publish(try JSONDecoder().decode(Snapshot.self, from: JSONSerialization.data(withJSONObject: snapshot)))
    try await until("the snapshot") { !store.archived.isEmpty && store.allWorkspaces.count == 3 }
    #expect(store.workspaces.map(\.id) == ["local", "w2"], "an archived workspace isn't live")
    store.unarchive("z", into: work.key)
    let into = try #require(fake.asked.last?.input)
    #expect(into["kind"] as? String == "session.unarchive" && into["workspace_id"] as? String == "w2" && targetIDs(into) == ["z"])
    #expect(store.archivedCount == 1 && store.archivedBlocks.map { $0.workspace?.name } == ["Old"])

    fake.failures["mutate"] = "the workspace \"Old\" can't come back"
    fake.codes["mutate"] = "conflict"
    var asked: (Workspace, Bool, String)?
    store.onUnarchiveWorkspaceClash = { asked = ($0, $1, $2) }
    store.workspaces.append(Workspace(id: "w8", name: "Old"))
    store.unarchiveWorkspace(old.key, sessions: true)
    #expect(asked?.0.id == "w3" && asked?.1 == true && asked?.2 == "Old 2")
    #expect(fake.asked.last?.input["flag"] as? Bool == true)
}

@Test func aJobsWorkspaceIsItsScheduleGroups() throws {
    var job = Job()
    job.workspaceID = "local"
    #expect(JobDraft(job).workspaceID == "", "the default shows as the picker's default")
    job.workspaceID = "w2"
    var draft = JobDraft(job)
    #expect(draft.workspaceID == "w2" && draft.job.workspaceID == "w2")
    let encoded = try JSONSerialization.jsonObject(with: JSONEncoder().encode(draft.job)) as? [String: Any]
    #expect(encoded?["workspace_id"] as? String == "w2")
    draft.workspaceID = ""
    let none = try JSONSerialization.jsonObject(with: JSONEncoder().encode(draft.job)) as? [String: Any]
    #expect(none?["workspace_id"] == nil)
    #expect(JobDraft(job).changes(to: draft) == ["workspace"])
}
