import Foundation
import Testing

@testable import AgentCommand

// The collapsed sidebar: what its icons count, and where a click on one goes.

@Test func theStripCountsAgentsByStatusThenTerminals() throws {
    let sessions = try [
        makeSession(id: "a", status: "paused"), makeSession(id: "b", status: "busy"), makeSession(id: "c", status: "waiting"),
        makeSession(id: "d", status: "busy"), makeSession(id: "e", status: "error"), makeSession(id: "f", status: "archived"),
        makeSession(id: "g", status: "new-status"), makeSession(id: "h", status: "starting"), makeSession(id: "i", status: "finished"),
        makeSession(id: "t", harness: "terminal", status: "running"), makeSession(id: "u", harness: "terminal", status: "running"),
        // An agent you started in a terminal.
        makeSession(id: "v", harness: "terminal", status: "done", agent: "claude"),
    ]
    let items = SidebarStrip.items(sessions)
    #expect(items.map(\.title) == [
        "1 agent waiting", "1 agent with an error", "2 agents busy", "1 agent starting", "1 agent done", "1 agent paused",
        "1 agent finished", "1 agent with an unknown status", "2 terminals",
    ])
    #expect(Set(items.map(\.mark)).count == items.count, "statuses that share a color have marks of their own")
    #expect(SidebarStrip.items([]).isEmpty)
    #expect(SidebarStrip.items(try [makeSession(id: "t", harness: "terminal", status: "running")]).map(\.title) == ["1 terminal"])
}

@Test func anIconGoesToTheNextSessionItCountsAndRound() throws {
    let sessions = try ["a", "b", "c", "d"].map { try makeSession(id: $0, status: $0 == "b" ? "done" : "waiting") }
    func next(_ status: String, _ selected: String?) -> String? { SidebarStrip.next(.agents(status), in: sessions, after: selected) }
    #expect(next("waiting", nil) == "a")
    #expect(next("waiting", "a") == "c")
    #expect(next("waiting", "b") == "c", "from one it doesn't count")
    #expect(next("waiting", "d") == "a")
    #expect(next("done", "b") == "b", "the only one")
    #expect(next("error", "a") == nil)
    #expect(SidebarStrip.next(.terminals, in: sessions, after: nil) == nil)
}

@MainActor @Test func theStripCountsWhatTheSidebarListsAndWhatItsGroupsHide() throws {
    try isolateFromTheRealDaemon()
    let store = SessionStore()
    store.defaults = try #require(UserDefaults(suiteName: "strip-\(UUID())"))
    store.options = SidebarOptions()
    store.filter = .all
    store.groups = [SessionGroup(id: "g", name: "g")]
    var inGroup = try makeSession(id: "a", status: "waiting")
    inGroup.groupID = "g"
    store.sessions = try [inGroup, makeSession(id: "b", status: "waiting"), makeSession(id: "c", status: "waiting", host: "studio")]
    store.toggleCollapsed("g")
    #expect(!store.sidebarIDs.contains("a"))
    #expect(Set(store.stripSessions.map(\.id)) == ["a", "b", "c"], "a collapsed group's sessions count")
    store.filter = .local
    #expect(Set(store.stripSessions.map(\.id)) == ["a", "b"], "a host's doesn't, filtered out")

    // Going to one leaves the header you'd selected.
    store.selectGroup("g")
    var shown: [String] = []
    store.onLook = { shown.append($0) }
    store.showNextInStrip(.agents("busy"))
    #expect(shown.isEmpty && store.selectedGroupKey == "g")
    store.showNextInStrip(.agents("waiting"))
    #expect(shown.count == 1 && store.selectedGroupKey == nil)
}

@MainActor @Test func theSidebarsSizeIsKept() throws {
    try isolateFromTheRealDaemon()
    let defaults = try #require(UserDefaults(suiteName: "strip-size-\(UUID())"))
    #expect(SidebarSize.load(defaults) == SidebarSize(collapsed: false, width: nil))
    let store = SessionStore()
    store.defaults = defaults
    store.sidebarSize = SidebarSize(collapsed: true, width: 300)
    #expect(SidebarSize.load(defaults) == SidebarSize(collapsed: true, width: 300))
    SidebarSize(width: 4000).save(defaults)
    #expect(SidebarSize.load(defaults).width == 360, "never wider than it can be")
}
