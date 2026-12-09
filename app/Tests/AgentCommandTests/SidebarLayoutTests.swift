import Foundation
import Testing

@testable import AgentCommand

// The sidebar is built from the daemon's structure (groups, sets) and this app's
// own options (D2): grouping, sort, collapse and the numbers are the app's.

private func session(_ id: String, group: String? = nil, name: String? = nil, status: String = "done",
                     cwd: String = "/tmp", activity: String? = nil) throws -> Session {
    var s = try makeSession(id: id, name: name ?? id, cwd: cwd, status: status)
    s.groupID = group
    s.lastEventAt = activity
    return s
}

private let groups = [
    SessionGroup(id: "web", name: "web", color: "green", order: 20),
    SessionGroup(id: "api", name: "api", color: "blue", order: 10),
    SessionGroup(id: "old", name: "old", archivedAt: "2026-11-01T00:00:00Z", order: 5),
]

/// Rows as "[group] id id", for reading at a glance.
private func render(_ rows: [SidebarRow]) -> String {
    rows.map { row in
        switch row {
        case .workspace(let h): "<\(h.workspace.name)\(h.collapsed ? "+" : "")>"
        case .header(let h): "[\(h.group.name)\(h.collapsed ? "+" : "")]"
        case .noGroup(let h): "[\(h.title)]"
        case .session(let s, _, _, _): s.id
        }
    }.joined(separator: " ")
}

@Test func groupsShowInTheOrderYouArrangedThemThenNoGroup() throws {
    let sessions = try [session("a", group: "web"), session("b"), session("c", group: "api"), session("d", group: "old")]
    let rows = SidebarLayout.rows(sessions: sessions, groups: groups, sets: [], options: SidebarOptions())
    // d's group is archived: it's in no group. An empty group still shows, to drop into.
    #expect(render(rows) == "[api] c [web] a [No group] b d")
    let empty = SidebarLayout.rows(sessions: try [session("a", group: "web")], groups: groups, sets: [], options: SidebarOptions())
    #expect(render(empty) == "[api] [web] a", "no No group line with nothing in it")
}

@Test func withNoGroupsOrInListModeThereAreNoHeaders() throws {
    let sessions = try [session("a", group: "web"), session("b")]
    #expect(render(SidebarLayout.rows(sessions: sessions, groups: [], sets: [], options: SidebarOptions())) == "a b")
    var list = SidebarOptions()
    list.mode = .list
    #expect(render(SidebarLayout.rows(sessions: sessions, groups: groups, sets: [], options: list)) == "a b")
}

@Test func aCollapsedGroupShowsItsHeaderWithWhatNeedsYou() throws {
    let sessions = try [session("a", group: "api"), session("w", group: "api", status: "waiting"), session("b")]
    var options = SidebarOptions()
    options.collapsed = ["api"]
    let rows = SidebarLayout.rows(sessions: sessions, groups: groups, sets: [], options: options)
    #expect(render(rows) == "[api+] [web] [No group] b")
    guard case .header(let header) = rows[0] else { Issue.record("no header"); return }
    #expect(header.count == 2 && header.urgent?.reason == "waiting")
    #expect(SidebarLayout.sessionIDs(rows) == ["b"], "a collapsed group's sessions aren't numbered")

    // While filtering, matches show even in a collapsed group, and empty groups go.
    let filtered = SidebarLayout.rows(sessions: sessions, groups: groups, sets: [], options: options, filtering: true)
    #expect(render(filtered) == "[api] a w [No group] b")
}

@Test func eachSortKeepsTiesInCreationOrder() throws {
    let sessions = try [
        session("1", name: "beta", status: "busy", cwd: "/w/zeta", activity: "2026-11-20T09:00:02Z"),
        session("2", name: "alpha 10", status: "waiting", cwd: "/w/api", activity: "2026-11-20T09:00:01.5Z"),
        session("3", name: "alpha 9", status: "done", cwd: "/w/api", activity: "2026-11-20T09:00:03Z"),
    ]
    func order(_ sort: SidebarOptions.Sort, descending: Bool = false) -> [String] {
        SidebarLayout.sort(sessions, by: sort, descending: descending).map(\.id)
    }
    #expect(order(.created) == ["1", "2", "3"])
    #expect(order(.created, descending: true) == ["1", "2", "3"], "created ties are all ties: kept in creation order")
    #expect(order(.name) == ["3", "2", "1"], "numbers in names sort naturally: alpha 9 before alpha 10")
    #expect(order(.activity) == ["2", "1", "3"])
    #expect(order(.activity, descending: true) == ["3", "1", "2"])
    #expect(order(.status) == ["2", "1", "3"], "waiting, then busy, then done")
    #expect(order(.folder) == ["3", "2", "1"], "by folder name, then by name")
}

@Test func aSetStaysTogetherWhereverItsFirstMemberSorts() throws {
    let sessions = try [session("a", name: "c"), session("b", name: "a"), session("x", name: "b")]
    var options = SidebarOptions()
    options.sort = .name
    let rows = SidebarLayout.rows(sessions: sessions, groups: [], sets: [["a", "b"]], options: options)
    // By name: b (a), x (b), a (c). The set a,b goes where b sorts, in the set's order.
    #expect(render(rows) == "a b x")
    let links: [SetLink] = rows.compactMap { if case .session(_, let link, _, _) = $0 { link } else { nil } }
    #expect(links == [SetLink.first, .last, .none])
}

@Test func theStatusOrderMatchesTheCLIs() throws {
    let ranks = try ["waiting", "error", "busy", "starting", "paused", "archived"].map {
        SidebarLayout.statusRank(try makeSession(id: $0, status: $0))
    }
    #expect(ranks == [0, 1, 2, 5, 6, 7])
    #expect(SidebarLayout.statusRank(try makeSession(id: "d", status: "done", unseen: true)) == 3)
    #expect(SidebarLayout.statusRank(try makeSession(id: "d", status: "done")) == 4)
}

@Test func optionsAreKeptForNextTime() throws {
    let defaults = try #require(UserDefaults(suiteName: "acmd.tests.\(UUID().uuidString)"))
    #expect(SidebarOptions.load(defaults) == SidebarOptions(), "groups, by creation, before anything is chosen")
    var options = SidebarOptions()
    options.mode = .list
    options.sort = .activity
    options.descending = true
    options.collapsed = ["api"]
    options.save(defaults)
    #expect(SidebarOptions.load(defaults) == options)
    #expect(SidebarOptions.Mode.allCases.map(\.title) == ["Groups", "List"])
    #expect(SidebarOptions.Sort.allCases.map(\.title) == ["Created", "Name", "Activity", "Status", "Folder"])
}

@Test func droppingSessionsOnAGroupMovesThemThere() {
    let item = SidebarDrop.sessionItem("a")
    #expect(SidebarDrop.action(items: [item], onto: "api", groups: groups) == .moveSessions(["a"], to: "api"))
    #expect(SidebarDrop.action(items: [item], onto: "api", groups: groups, marked: ["a", "c"]) == .moveSessions(["a", "c"], to: "api"),
            "a marked session takes the other marked ones")
    #expect(SidebarDrop.action(items: [item], onto: "api", groups: groups, marked: ["z"]) == .moveSessions(["a"], to: "api"),
            "an unmarked one goes alone")
    #expect(SidebarDrop.action(items: [item], onto: SidebarLayout.noGroupKey(""), groups: groups) == .moveSessions(["a"], to: "nogroup:"),
            "onto No group: out of their group")
    #expect(SidebarDrop.action(items: [], onto: "api", groups: groups) == nil)
    #expect(SidebarDrop.action(items: ["file:///x"], onto: "api", groups: groups) == nil)
}

@Test func droppingAGroupOnAnotherPutsItBeforeIt() {
    let web = SidebarDrop.groupItem("web")
    #expect(SidebarDrop.action(items: [web], onto: "api", groups: groups) == .moveGroup("web", before: "api", after: nil))
    let noGroup = SidebarLayout.noGroupKey("")
    #expect(SidebarDrop.action(items: [SidebarDrop.groupItem("api")], onto: noGroup, groups: groups)
            == .moveGroup("api", before: nil, after: "web"), "onto No group: after the last group")
    #expect(SidebarDrop.action(items: [web], onto: noGroup, groups: groups) == nil, "already last")
    #expect(SidebarDrop.action(items: [web], onto: SidebarLayout.noGroupKey("studio"), groups: groups) == nil, "another host's")
    #expect(SidebarDrop.action(items: [web], onto: "web", groups: groups) == nil, "onto itself")
    #expect(SidebarDrop.action(items: [web], onto: "nope", groups: groups) == nil)
}

@Test func attentionAndGroupsDecodeFromTheDaemon() throws {
    let s: Session = try JSONDecoder().decode(Session.self, from: Data("""
        {"id":"a","name":"a","cwd":"/","status":"waiting","kind":"hosted","unseen":false,"harness_kind":"claude",
         "claude_session_id":"","group_id":"api","last_event_at":"2026-11-20T09:00:00Z",
         "attention":{"rank":1,"reason":"waiting","since":"2026-11-20T08:59:00.25Z"}}
        """.utf8))
    #expect(s.groupID == "api" && s.attention?.rank == 1 && s.attention?.reason == "waiting")
    #expect(s.attention?.sinceDate == Timestamps.date("2026-11-20T08:59:00.25Z"))
    #expect(SessionAttention(rank: 1, reason: "x", since: "not a time").sinceDate == .distantPast)
    let g: SessionGroup = try JSONDecoder().decode(SessionGroup.self, from: Data("""
        {"type":"group","id":"api","name":"api","color":"blue","order":10,"is_default":false}
        """.utf8))
    #expect(g.color == "blue" && g.order == 10 && !g.isArchived)
}

@MainActor
@Test func theStoreCollapsesGroupsAndKeepsItsView() throws {
    let store = SessionStore()
    store.defaults = try #require(UserDefaults(suiteName: "acmd.tests.\(UUID().uuidString)"))
    store.filter = .all
    store.groups = groups
    store.sessions = try [session("a", group: "api"), session("b")]
    #expect(store.sidebarIDs == ["a", "b"])
    store.toggleCollapsed("api")
    #expect(store.sidebarIDs == ["b"] && SidebarOptions.load(store.defaults).collapsed == ["api"], "kept for next time")
    #expect(store.sessionID(number: 1) == "b", "numbers count what you can see")
    store.toggleCollapsed("api")
    #expect(store.sidebarIDs == ["a", "b"])
}

// What the app asks the daemon for. These share the test socket, so they take
// turns with the store's other daemon tests.
extension UsesSharedSpeech {
    @Suite @MainActor
    struct GroupCallsTests {
        private func sent(_ daemon: FakeDaemon, count: Int) async throws -> [[String: Any]] {
            try await until("the mutations") { daemon.received("mutate").count >= count }
            return daemon.received("mutate")
        }

        @Test func deletingFromTheArchivePurgesByID() async throws {
            let daemon = try FakeDaemon()
            defer { daemon.stop() }
            let store = SessionStore()
            store.sessions = try [session("a", status: "archived"), session("b", status: "archived"), session("c")]
            store.purge("a")
            store.clearArchive()
            let all = try await sent(daemon, count: 2)
            #expect(all.map { $0["kind"] as? String } == ["session.purge", "session.purge"])
            let sent = Set(all.compactMap { targetIDs($0) })
            #expect(sent == [["a"], ["a", "b"]], "only archived sessions are cleared")
        }

        @Test func groupChangesNameTheGroupByID() async throws {
            let daemon = try FakeDaemon()
            defer { daemon.stop() }
            let store = SessionStore()
            store.groups = [SessionGroup(id: "api", name: "API"), SessionGroup(id: "web", name: "Web")]
            store.renameGroup("api", to: "backend")
            store.setGroupColor("api", "red")
            store.deleteGroup("web")
            store.moveSessions(["a", "b"], to: "api")
            let all = try await sent(daemon, count: 4)
            #expect(all.map { $0["kind"] as? String } == ["group.rename", "group.color", "group.delete", "session.move"])
            #expect(all[0]["group_id"] as? String == "api" && all[0]["text"] as? String == "backend")
            #expect(all[1]["color"] as? String == "red")
            #expect(targetIDs(all[3]) == ["a", "b"] && all[3]["group_id"] as? String == "api")
            #expect(all.allSatisfy { $0["host"] == nil }, "this Mac's groups name no host")
            #expect(all.allSatisfy { $0["flag"] == nil }, "no group is moved up or down by a flag")
        }

        @Test func movingAGroupNamesItsNeighbour() async throws {
            let daemon = try FakeDaemon()
            defer { daemon.stop() }
            let store = SessionStore()
            store.groups = groups
            store.moveGroup("web", by: -1) // above api
            store.moveGroup("api", by: 1) // below web
            store.moveGroup("api", by: -1) // already first: nothing
            store.perform(.moveGroup("web", before: nil, after: "api"))
            let all = try await sent(daemon, count: 3)
            #expect(all.count == 3)
            #expect(all[0]["before"] as? String == "api" && all[0]["after"] == nil)
            #expect(all[1]["after"] as? String == "web")
            #expect(all[2]["group_id"] as? String == "web" && all[2]["after"] as? String == "api")
        }

        @Test func aNewGroupIsMadeThenFilled() async throws {
            let daemon = try FakeDaemon()
            defer { daemon.stop() }
            daemon.reply("mutate", ["id": "g1", "name": "fresh"])
            let store = SessionStore()
            store.createGroup("fresh", moving: ["a"])
            let all = try await sent(daemon, count: 2)
            #expect(all[0]["kind"] as? String == "group.create" && all[0]["text"] as? String == "fresh")
            #expect(all[1]["kind"] as? String == "session.move" && all[1]["group_id"] as? String == "g1")
            #expect(targetIDs(all[1]) == ["a"])
        }

        @Test func aDropOfSessionsMovesThemAndClearsTheMarks() async throws {
            let daemon = try FakeDaemon()
            defer { daemon.stop() }
            let store = SessionStore()
            store.sessions = [try makeSession(id: "a")]
            store.groups = groups
            store.setSidebarFocused(true)
            store.setCursor("a")
            store.toggleMarkAtCursor()
            store.perform(.moveSessions(["a"], to: "api"))
            #expect(store.markedIDs.isEmpty)
            let all = try await sent(daemon, count: 1)
            #expect(all[0]["kind"] as? String == "session.move")
        }
    }
}

@Test func rowsHaveIDsThatNeverClash() throws {
    // A group and a session with the same id are still two rows to the list.
    let sessions = try [session("api", group: "api")]
    let rows = SidebarLayout.rows(sessions: sessions, groups: groups, sets: [], options: SidebarOptions())
    #expect(rows.map(\.id) == ["group:api", "api", "group:web"])
    #expect(Set(rows.map(\.id)).count == rows.count)
}

/// A host's tree comes after this Mac's, as the host arranges it: its groups
/// named with the host, then its own "No group" line, and its sessions only
/// ever in its own groups.
@Test func eachHostsTreeFollowsThisMacsGroups() throws {
    let groups = [
        SessionGroup(id: "mine", name: "Mine", order: 1),
        SessionGroup(id: "s-api", name: "API", order: 2, host: "studio"),
        SessionGroup(id: "b-ops", name: "Ops", order: 1, host: "box"),
    ]
    var onStudio = try makeRemoteSession(id: "h1", host: "studio")
    onStudio.groupID = "s-api"
    var lost = try makeRemoteSession(id: "h2", host: "studio")
    lost.groupID = "gone" // a group the host no longer has: in no group, on its host
    var onBox = try makeRemoteSession(id: "h3", host: "box")
    onBox.groupID = "b-ops"
    let rows = SidebarLayout.rows(sessions: [try session("a", group: "mine"), try session("loose"), onStudio, lost, onBox], groups: groups,
                                  sets: [], options: SidebarOptions())
    let titles = rows.compactMap { row -> String? in
        switch row {
        case .workspace(let h): h.workspace.title
        case .header(let h): h.group.title
        case .noGroup(let h): h.title
        case .session: nil
        }
    }
    #expect(titles == ["Mine", "No group", "Ops · box", "API · studio", "No group · studio"])
    #expect(SidebarLayout.sessionIDs(rows) == ["a", "loose", "h3", "h1", "h2"])
    #expect(!SidebarLayout.cursorIDs(rows).contains { $0.hasPrefix("nogroup:") }, "the cursor passes No group by")
    #expect(SidebarLayout.groups(for: onStudio, in: groups).map(\.id) == ["s-api"], "only its host's groups")
    #expect(SidebarLayout.groups(for: try session("a"), in: groups).map(\.id) == ["mine"])
    let g: SessionGroup = try JSONDecoder().decode(SessionGroup.self, from: Data(#"{"id":"x","name":"N","host":"studio"}"#.utf8))
    #expect(g.host == "studio" && g.title == "N · studio")
    // Moving a host's sessions offers only that host's groups, and no group.
    let entries = Palette.groupEntries([onStudio], section: "s", groups: groups).map(\.title)
    #expect(entries.contains("Move to No Group") && !entries.contains("Move to Mine") && !entries.contains { $0.contains("box") })
    #expect(!Palette.groupEntries([lost], section: "s", groups: groups).map(\.title).contains("Move to No Group"),
            "not for a session that's in no group")
}

// A host's groups have their host's ids: the app tells them apart by key, and
// names the host in ops. No group is each machine's own too.
extension UsesSharedSpeech.GroupCallsTests {
    @Test func aHostsNoGroupIsNotThisMacs() async throws {
        let daemon = try FakeDaemon()
        defer { daemon.stop() }
        let store = SessionStore()
        let mine = SessionGroup(id: "g", name: "Work")
        let theirs = SessionGroup(id: "g", name: "Work", host: "studio")
        store.groups = [mine, theirs]
        var here = try makeSession(id: "a")
        here.groupID = "g"
        var there = try makeRemoteSession(id: "h", host: "studio")
        there.groupID = "g"
        store.sessions = [here, there]
        #expect(mine.key != theirs.key && store.group(key: theirs.key)?.host == "studio")
        store.moveSessions(["a", "h"], to: SidebarLayout.noGroupKey("")) // only this Mac's leaves
        store.moveSessions(["a", "h"], to: SidebarLayout.noGroupKey("studio")) // only studio's
        store.moveToNoGroup(["a", "h"]) // each on its own host
        let all = try await sent(daemon, count: 4)
        #expect(targetIDs(all[0]) == ["a"] && all[0]["host"] == nil && all[0]["group_id"] == nil)
        #expect(targetIDs(all[1]) == ["h"] && targetHosts(all[1]) == ["studio"] && all[1]["host"] as? String == "studio" && all[1]["group_id"] == nil)
        #expect(Set(all[2...].map { $0["host"] as? String ?? "" }) == ["", "studio"])
        store.moveSessions(["a"], to: "nope") // not a group: nothing

        // The sidebar: each machine's No group shows its own sessions.
        here.groupID = nil
        there.groupID = nil
        let rows = SidebarLayout.rows(sessions: [here, there], groups: [mine, theirs], sets: [], options: SidebarOptions())
        var under: [String: [String]] = [:]
        var current = ""
        for row in rows {
            switch row {
            case .workspace(let h): current = h.dropKey
            case .header(let h): current = h.group.key
            case .noGroup(let h): current = h.dropKey
            case .session(let s, _, _, _): under[current, default: []].append(s.id)
            }
        }
        #expect(under["nogroup:"] == ["a"] && under["nogroup:studio"] == ["h"])
        #expect(Set(rows.map(\.id)).count == rows.count, "every row its own id")
    }
}

// MARK: Focus, the cursor, ⌘N's group and the Archived section (PAN-180)

@Test func focusOpensOneGroupAndLeavingBringsBackWhatWasCollapsed() {
    var options = SidebarOptions()
    options.mode = .list
    options.collapsed = ["web"]
    options.focus("api", groups: groups)
    #expect(options.focused == "api" && options.mode == .groups)
    #expect(options.collapsed == ["web", "old"], "every other group collapses")
    options.focus("web", groups: groups)
    #expect(options.collapsed == ["api", "old"] && options.beforeFocus == ["web"], "focusing another keeps what was before")
    options.clearFocus()
    #expect(options.focused == nil && options.beforeFocus == nil && options.collapsed == ["web"])
    options.clearFocus()
    #expect(options.collapsed == ["web"], "leaving focus with none changes nothing")
}

@Test func focusEndsWhenItsGroupGoes() {
    var options = SidebarOptions()
    options.focus("web", groups: groups)
    options.keepFocus(among: groups)
    #expect(options.focused == "web")
    options.keepFocus(among: groups.filter { $0.id != "web" })
    #expect(options.focused == nil && options.collapsed.isEmpty)
}

@Test func focusIsKeptWithTheRestOfTheView() throws {
    let defaults = try #require(UserDefaults(suiteName: "acmd.tests.\(UUID().uuidString)"))
    var options = SidebarOptions()
    options.focus("api", groups: groups)
    options.save(defaults)
    #expect(SidebarOptions.load(defaults) == options)
    // A view saved before focus was kept here still loads.
    defaults.set(Data(#"{"mode":"groups","sort":"name","descending":false,"collapsed":["web"]}"#.utf8), forKey: SidebarOptions.key)
    let old = SidebarOptions.load(defaults)
    #expect(old.sort == .name && old.collapsed == ["web"] && old.focused == nil)
}

@Test func theCursorStopsOnHeadersAndSessions() throws {
    let rows = SidebarLayout.rows(sessions: try [session("a", group: "web"), session("b")], groups: groups, sets: [], options: SidebarOptions())
    #expect(SidebarLayout.cursorIDs(rows) == ["group:api", "group:web", "a", "b"], "No group isn't a stop")
    #expect(SidebarLayout.sessionIDs(rows) == ["a", "b"], "numbers count only sessions")
    #expect(SidebarLayout.groupKey(cursor: SidebarLayout.headerID("web")) == "web" && SidebarLayout.groupKey(cursor: "a") == nil)
}

@Test func commandNStartsInTheSelectedGroupThenTheSessionsThenTheFocusedOne() throws {
    let inWeb = try session("a", group: "web")
    func group(_ selectedGroup: String?, _ selected: Session?, _ focused: String?) -> String? {
        SidebarLayout.newSessionGroup(selectedGroup: selectedGroup, selected: selected, focused: focused, groups: groups)?.id
    }
    #expect(group("api", inWeb, "web") == "api")
    #expect(group(nil, inWeb, "api") == "web")
    #expect(group(nil, nil, "api") == "api")
    #expect(group(nil, nil, nil) == nil, "nothing: no group")
    #expect(group("old", nil, nil) == nil, "an archived group isn't one to start in")
    #expect(group(nil, try session("b"), "api") == nil, "a session in no group starts in no group")
    let onStudio = SessionGroup(id: "g", name: "ops", host: "studio")
    let found = SidebarLayout.newSessionGroup(selectedGroup: onStudio.key, selected: nil, focused: nil, groups: groups + [onStudio])
    #expect(found == onStudio, "a host's group, for a session on that host")
}

@Test func commandNStartsInTheSelectedGroupsPathElseTheSelectedSessionsFolder() throws {
    let auth = try session("zz", group: "c", cwd: "/w/api/auth")
    func place(_ selectedGroup: String?, _ selected: Session?, _ focused: String? = nil,
               sessions: [Session] = []) -> NewSessionPlace {
        SidebarLayout.newSessionPlace(selectedGroup: selectedGroup, selected: selected, focused: focused,
                                      groups: family, sessions: sessions)
    }
    #expect(place("p", nil) == NewSessionPlace(host: "", path: "/w/api", group: family[0]), "a folder's header: its path")
    #expect(place(nil, auth) == NewSessionPlace(host: "", path: "/w/api/auth", group: family[1]),
            "a session: its folder, in its group")
    #expect(place(nil, try session("a", group: "p", cwd: "/w/api/auth")).path == "/w/api/auth",
            "a session in a folder: its own folder, not the folder's path")
    #expect(place(nil, try session("b", cwd: "/w/loose")) == NewSessionPlace(host: "", path: "/w/loose", group: nil),
            "a session in no group: its folder, in no group")
    #expect(place("c", nil, sessions: [auth]).path == "/w/api/auth", "a group's header: its newest session's folder")
    #expect(place(nil, nil, "p").path == "/w/api", "nothing selected: the focused group's path")
    #expect(place("o", nil).path == nil, "a group with no path or sessions: ask")
    #expect(place(nil, nil) == NewSessionPlace(host: "", path: nil, group: nil), "nothing at all: ask")

    var onStudio = try session("s", cwd: "/srv/app")
    onStudio.host = "studio"
    #expect(place(nil, onStudio) == NewSessionPlace(host: "studio", path: "/srv/app", group: nil),
            "a host's session in no group: on that host, in its folder")
    let ops = SessionGroup(id: "g", name: "ops", host: "studio", path: "/srv")
    let fromHeader = SidebarLayout.newSessionPlace(selectedGroup: ops.key, selected: nil, focused: nil, groups: [ops], sessions: [])
    #expect(fromHeader == NewSessionPlace(host: "studio", path: "/srv", group: ops), "a host's folder: on that host, at its path")
}

@Test func commandNAsksOnlyWhenItCantStartInAFolder() {
    let folder = SessionGroup(id: "p", name: "Backend", path: "/w/api")
    let none: (String) -> Bool = { _ in false }
    #expect(NewSessionPlace(host: "", path: "/w/x", group: nil).folder { $0 == "/w/x" } == "/w/x", "a folder that's there")
    #expect(NewSessionPlace(host: "", path: "/w/x", group: nil).folder(exists: none) == nil, "a missing folder on this Mac asks")
    #expect(NewSessionPlace(host: "", path: "/w/api", group: folder).folder(exists: none) == "/w/api",
            "a folder group's missing path: the daemon makes it again")
    #expect(NewSessionPlace(host: "studio", path: "/srv", group: nil).folder(exists: none) == "/srv",
            "a host checks its own folders")
    #expect(NewSessionPlace(host: "", path: nil, group: folder).folder { _ in true } == nil, "no folder asks")
}

@Test func theArchivedSectionShowsEachSessionUnderItsGroup() throws {
    func archived(_ id: String, _ group: String?) throws -> Session { try session(id, group: group, status: "archived") }
    let empty = SessionGroup(id: "gone", name: "gone", archivedAt: "2026-11-02T00:00:00Z", order: 1)
    let sections = SidebarLayout.archivedSections(
        sessions: try [archived("c", "old"), archived("b", nil), archived("a", "web"), archived("d", "nowhere")],
        groups: groups + [empty])
    // Live and archived groups, in their order, then no group; an archived group
    // shows even with nothing in it, to bring it back. One whose group is gone is in no group.
    #expect(sections.map(\.title) == ["gone", "old", "web", "No group"])
    #expect(sections.map { $0.sessions.map(\.id) } == [[], ["c"], ["a"], ["b", "d"]])
    #expect(sections.last?.group == nil && sections.last?.id == "nogroup:")
    #expect(SidebarLayout.archivedSections(sessions: [], groups: groups).map(\.id) == ["old"])
}

// MARK: Folders (PAN-188)

@Test func aGroupWithAPathIsAFolder() throws {
    let folder: SessionGroup = try JSONDecoder().decode(SessionGroup.self, from: Data(#"{"id":"f","name":"api","path":"/w/api"}"#.utf8))
    #expect(folder.isFolder && folder.path == "/w/api" && folder.symbol == "folder")
    let group = SessionGroup(id: "g", name: "Backend")
    #expect(!group.isFolder && group.symbol == "circle.fill")
}

// A folder's header shows its path, as a session's row does (PAN-196).
@Test func aFolderShowsItsPathAndAGroupShowsNone() {
    let home = NSHomeDirectory()
    #expect(SessionGroup(id: "f", name: "api", path: home + "/w/api").shownPath == "~/w/api")
    #expect(SessionGroup(id: "f", name: "api", path: "/srv/api").shownPath == "/srv/api")
    // A host's home isn't this Mac's: its path is as the host gave it.
    #expect(SessionGroup(id: "f", name: "api", host: "box", path: home + "/w/api").shownPath == home + "/w/api")
    #expect(SessionGroup(id: "g", name: "Backend").shownPath == nil)
}

// MARK: Nested groups (PAN-189)

private let family = [
    SessionGroup(id: "p", name: "Backend", order: 10, path: "/w/api"),
    SessionGroup(id: "c", name: "Workers", order: 20, parent: "p"),
    SessionGroup(id: "o", name: "Docs", order: 30),
    SessionGroup(id: "lost", name: "Lost", order: 40, parent: "gone"),
]

@Test func aGroupInsideAnotherComesAfterItsParentsSessions() throws {
    let sessions = try [session("a", group: "p"), session("b", group: "c", status: "waiting"), session("d", group: "o")]
    let rows = SidebarLayout.rows(sessions: sessions, groups: family, sets: [], options: SidebarOptions())
    #expect(render(rows) == "[Backend] a [Workers] b [Docs] d [Lost]", "a group whose parent is gone is at the top")
    guard case .header(let parent) = rows[0], case .header(let child) = rows[2] else { Issue.record("no headers"); return }
    #expect(parent.depth == 0 && child.depth == 1 && parent.count == 2, "a parent counts what's under it")

    var options = SidebarOptions()
    options.collapsed = ["p"]
    let collapsed = SidebarLayout.rows(sessions: sessions, groups: family, sets: [], options: options)
    #expect(render(collapsed) == "[Backend+] [Docs] d [Lost]", "a collapsed parent hides its children")
    if case .header(let h) = collapsed[0] { #expect(h.urgent?.reason == "waiting", "and shows what needs you under it") }

    // Filtering keeps a parent whose child has a match.
    let filtered = SidebarLayout.rows(sessions: [try session("b", group: "c")], groups: family, sets: [], options: options, filtering: true)
    #expect(render(filtered) == "[Backend] [Workers] b")
}

@Test func aSessionIsALevelInFromItsGroup() throws {
    let sessions = try [session("a", group: "p"), session("b", group: "c"), session("n")]
    let rows = SidebarLayout.rows(sessions: sessions, groups: family, sets: [], options: SidebarOptions())
    let depths = rows.compactMap { row -> String? in
        if case .session(let s, _, let depth, _) = row { "\(s.id)\(depth)" } else { nil }
    }
    #expect(depths == ["a1", "b2", "n0"], "a session in no group is at the edge")
    let list = SidebarLayout.rows(sessions: sessions, groups: [], sets: [], options: SidebarOptions())
    #expect(list.allSatisfy { if case .session(_, _, 0, _) = $0 { true } else { false } }, "with no groups, all are at the edge")
}

@Test func groupsNestTwoLevelsAndMoveAmongTheirSiblings() {
    #expect(SidebarLayout.nestedGroups(family).map { "\($0.group.id)\($0.depth)" } == ["p0", "c1", "o0", "lost0"])
    #expect(SidebarLayout.parents(for: family[2], in: family).map(\.id) == ["p"], "Docs can go inside Backend, a top-level group")
    #expect(SidebarLayout.parents(for: family[0], in: family).isEmpty, "Backend has a group inside it: no third level")
    #expect(SidebarLayout.parents(for: family[1], in: family).map(\.id) == ["o"], "not its own parent, nor itself")
    #expect(SidebarLayout.family("p", in: family) == ["p", "c"])

    // Dragging reorders among siblings only.
    #expect(SidebarDrop.action(items: [SidebarDrop.groupItem("o")], onto: "p", groups: family) == .moveGroup("o", before: "p", after: nil))
    #expect(SidebarDrop.action(items: [SidebarDrop.groupItem("c")], onto: "o", groups: family) == nil, "a child among the top level")
    #expect(SidebarDrop.action(items: [SidebarDrop.groupItem("c")], onto: SidebarLayout.noGroupKey(""), groups: family) == nil)
}

@Test func focusKeepsAChildsParentAndAParentsChildrenOpen() {
    var options = SidebarOptions()
    options.focus("c", groups: family)
    #expect(options.collapsed == ["o", "lost"], "focusing Workers keeps Backend open, or it wouldn't show")
    options.focus("p", groups: family)
    #expect(options.collapsed == ["o", "lost"], "focusing Backend keeps Workers open")
}

@Test func aGroupsNewSessionsStartAtTheClosestPath() throws {
    let recent = try session("zz", group: "c", cwd: "/w/api/auth")
    let older = try session("a", group: "c", cwd: "/w/old")
    #expect(SidebarLayout.closestPath(family[0], groups: family, sessions: []) == "/w/api", "a folder: its path")
    #expect(SidebarLayout.closestPath(family[1], groups: family, sessions: [older, recent]) == "/w/api/auth", "its most recent session's folder")
    #expect(SidebarLayout.closestPath(family[1], groups: family, sessions: []) == "/w/api", "else its parent folder's path")
    #expect(SidebarLayout.closestPath(family[2], groups: family, sessions: []) == nil, "else where it starts today")
    let g: SessionGroup = try JSONDecoder().decode(SessionGroup.self, from: Data(#"{"id":"c","name":"W","parent":"p","host":"studio"}"#.utf8))
    #expect(g.parentKey == SessionGroup.key("studio", "p") && SessionGroup(id: "x", name: "x").parentKey == nil)
}

// MARK: Clearing the archive (PAN-199)

@Test func clearArchiveTakesThisMacsArchivedSessionsAndEmptyArchivedGroups() throws {
    let at = "2026-11-02T00:00:00Z"
    let done = SessionGroup(id: "done", name: "done", archivedAt: at, order: 1)
    let empty = SessionGroup(id: "empty", name: "empty", archivedAt: at, order: 2)
    let inner = SessionGroup(id: "inner", name: "inner", archivedAt: at, order: 3, parent: "empty")
    let held = SessionGroup(id: "held", name: "held", archivedAt: at, order: 4)
    let heldInner = SessionGroup(id: "kid", name: "kid", archivedAt: at, order: 5, parent: "held")
    let half = SessionGroup(id: "half", name: "half", archivedAt: at, order: 6)
    let halfLive = SessionGroup(id: "live", name: "live", order: 7, parent: "half")
    let hosts = SessionGroup(id: "h", name: "h", archivedAt: at, host: "studio")
    var onStudio = try makeSession(id: "s", status: "archived", capabilities: [])
    onStudio.host = "studio"
    let sessions = [try session("a", group: "done", status: "archived"), try session("b", status: "archived"),
                    try session("c", group: "kid", status: "busy"), onStudio]
    let clear = SidebarLayout.clearable(sessions: sessions, groups: [done, empty, inner, held, heldInner, half, halfLive, hosts])
    // Only this Mac's archived sessions; a host's can't be purged from here.
    #expect(clear.sessions.map(\.id) == ["a", "b"])
    // "done" goes with its last session, by the daemon; "empty" takes "inner";
    // "held" has a session in a group inside it, and "half" a live group in it.
    #expect(clear.groups.map(\.id) == ["empty"])
}

// A schedule group holds only its job's runs: nothing moves into it, its runs
// don't move out, and no group goes inside it (PAN-211).
@Test func aScheduleGroupTakesNoMoves() throws {
    let groups = [
        SessionGroup(id: "api", name: "api", order: 10),
        SessionGroup(id: "nightly", name: "Nightly", order: 20, parent: "api", jobID: "J1"),
        SessionGroup(id: "web", name: "web", order: 30),
    ]
    let schedule = groups[1]
    #expect(schedule.isSchedule && !schedule.takesMoves && schedule.symbol == "clock" && !groups[0].isSchedule)
    let run = try session("run", group: "nightly")
    let mine = try session("mine", group: "web")

    #expect(SidebarLayout.inScheduleGroup(run, groups: groups) && !SidebarLayout.inScheduleGroup(mine, groups: groups))
    #expect(SidebarLayout.groups(for: run, in: groups).isEmpty, "a run has nowhere to move to")
    #expect(SidebarLayout.groups(for: mine, in: groups).map(\.id) == ["api", "web"], "nor does anything move into a schedule group")
    #expect(!SidebarLayout.parents(for: groups[2], in: groups).contains(schedule), "no group goes inside one")

    #expect(SidebarDrop.action(items: [SidebarDrop.sessionItem("mine")], onto: "nightly", groups: groups) == nil)
    #expect(SidebarDrop.action(items: [SidebarDrop.sessionItem("run")], onto: "web", groups: groups, locked: ["run"]) == nil)
    #expect(SidebarDrop.action(items: [SidebarDrop.sessionItem("run")], onto: "web", groups: groups, marked: ["run", "mine"], locked: ["run"])
        == .moveSessions(["mine"], to: "web"), "the run stays; the rest move")

    #expect(Palette.groupEntries([run], section: "s", groups: groups).isEmpty)
    #expect(!Palette.groupEntries([mine], section: "s", groups: groups).contains { $0.title == "Move to Nightly" })

    let decoded = try JSONDecoder().decode(SessionGroup.self, from: Data(#"{"id":"n","name":"Nightly","job_id":"J1"}"#.utf8))
    #expect(decoded.jobID == "J1" && decoded.isSchedule)
}

@Test func aFanOutTakesNoMovesInButLetsSessionsOut() throws {
    let decoded = try JSONDecoder().decode(SessionGroup.self, from: Data(#"""
        {"id":"fo","name":"fix login","parent":"api","kind":"fanout","fanout":{"prompt":"Fix it","dir":"/w/api","worktree":true,
         "runs":[{"session_id":"a","harness_kind":"claude","settings":{"model":["opus"]}}]}}
        """#.utf8))
    let groups = [SessionGroup(id: "api", name: "api", order: 10), decoded, SessionGroup(id: "web", name: "web", order: 30)]
    #expect(decoded.isFanOut && !decoded.takesMoves && !decoded.holdsGroups && !decoded.isSchedule && decoded.symbol == "arrow.triangle.branch")
    #expect(decoded.fanOut == FanOut(prompt: "Fix it", dir: "/w/api", worktree: true,
                                     runs: [FanOut.Run(sessionID: "a", harnessKind: "claude", settings: ["model": ["opus"]])]))
    #expect(groups[0].holdsGroups && !groups[0].isFanOut)
    let inIt = try session("a", group: "fo")
    let mine = try session("mine", group: "web")
    #expect(SidebarLayout.groups(for: inIt, in: groups).map(\.id) == ["api", "web"], "its sessions can move out")
    #expect(!SidebarLayout.groups(for: mine, in: groups).contains(decoded), "nothing moves in")
    #expect(SidebarDrop.action(items: [SidebarDrop.sessionItem("mine")], onto: "fo", groups: groups) == nil)
    #expect(SidebarDrop.action(items: [SidebarDrop.sessionItem("a")], onto: "web", groups: groups) == .moveSessions(["a"], to: "web"))
    #expect(!SidebarLayout.parents(for: groups[2], in: groups).contains(decoded), "no group goes inside one")
    #expect(!Palette.groupEntries([mine], section: "s", groups: groups).contains { $0.title == "Move to fix login" })
}

/// A session that started from another, in the same group.
private func child(_ id: String, of parent: String, group: String? = nil, status: String = "done") throws -> Session {
    var s = try session(id, group: group, status: status)
    s.parentSession = parent
    return s
}

/// Rows as "id:depth" with "+" for hidden children and "-" for shown ones.
private func tree(_ rows: [SidebarRow]) -> String {
    rows.compactMap { row -> String? in
        guard case .session(let s, _, let depth, let children) = row else { return nil }
        let mark = switch children { case .none: ""; case .shown: "-"; case .hidden: "+" }
        return "\(s.id):\(depth)\(mark)"
    }.joined(separator: " ")
}

@Test func aSessionsChildrenAreUnderItALevelIn() throws {
    // b and c started from a, d from c; e is on its own. Sorted by status,
    // a child still follows its parent.
    let sessions = try [child("c", of: "a", group: "api", status: "waiting"), session("a", group: "api"), session("e", group: "api", status: "busy"),
                        child("b", of: "a", group: "api"), child("d", of: "c", group: "api")]
    var options = SidebarOptions()
    options.sort = .status
    let rows = SidebarLayout.rows(sessions: sessions, groups: groups, sets: [], options: options)
    #expect(render(rows) == "[api] e a c d b [web]")
    #expect(tree(rows) == "e:1 a:1- c:2- d:3 b:2")
    guard case .session(_, _, _, let children) = rows[2] else { Issue.record("no a"); return }
    #expect(children == .shown(2))

    // Hidden: a's arrow says how many, and they aren't numbered.
    options.collapsed = [SidebarLayout.childrenKey(sessions[1])]
    let hidden = SidebarLayout.rows(sessions: sessions, groups: groups, sets: [], options: options)
    #expect(tree(hidden) == "e:1 a:1+")
    #expect(SidebarLayout.sessionIDs(hidden) == ["e", "a"])
    // While filtering, every match shows.
    #expect(tree(SidebarLayout.rows(sessions: sessions, groups: groups, sets: [], options: options, filtering: true)) == "e:1 a:1- c:2- d:3 b:2")
}

@Test func aChildElsewhereShowsThereOnItsOwn() throws {
    // Moved to another group, or in a set, or its parent gone: it's a session like any other.
    let sessions = try [session("a", group: "api"), child("b", of: "a", group: "web"), child("c", of: "a", group: "api"),
                        child("d", of: "gone", group: "api")]
    let rows = SidebarLayout.rows(sessions: sessions, groups: groups, sets: [["a", "c"]], options: SidebarOptions())
    #expect(tree(rows) == "a:1 c:1 d:1 b:1", "c is in a's set, so it stays in the set")
    // Each other's parents, which shouldn't happen, still show.
    let loop = try [child("x", of: "y"), child("y", of: "x")]
    #expect(tree(SidebarLayout.rows(sessions: loop, groups: [], sets: [], options: SidebarOptions())) == "x:0- y:1")
    // A child on another host isn't its child.
    var far = try child("z", of: "a", group: nil)
    far.host = "studio"
    #expect(tree(SidebarLayout.rows(sessions: try [session("a"), far], groups: [], sets: [], options: SidebarOptions())) == "a:0 z:0")
    // In list view too, and deep chains stop going in.
    var chain = [try session("s0")]
    for i in 1...6 { chain.append(try child("s\(i)", of: "s\(i - 1)")) }
    var list = SidebarOptions()
    list.mode = .list
    #expect(tree(SidebarLayout.rows(sessions: chain, groups: groups, sets: [], options: list)) == "s0:0- s1:1- s2:2- s3:3- s4:4- s5:4- s6:4")
}
