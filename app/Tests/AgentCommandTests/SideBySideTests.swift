import CoreGraphics
import Foundation
import Testing

@testable import AgentCommand

// Side by side shows sessions in equal columns in place of the panes, and goes
// back to them as they were. It's never a set, and never saved.

private func panes(_ tree: PaneTree) -> [String] { tree.leaves.compactMap(\.session) }

private func widths(_ tree: PaneTree) -> [CGFloat] {
    tree.layout(in: CGRect(x: 0, y: 0, width: 600, height: 400), thickness: 0).panes.map { $0.rect.width.rounded() }
}

@Test func columnsAreEqual() {
    let three = PaneTree.columns(["a", "b", "c"], focus: "b")
    #expect(panes(three) == ["a", "b", "c"] && three.focusedSession == "b")
    #expect(widths(three) == [200, 200, 200])
    #expect(widths(PaneTree.columns(["a", "b", "c", "d"])) == [150, 150, 150, 150])
    #expect(PaneTree.columns(["a", "b"], focus: "x").focusedSession == "a", "a session not there: the first")
    #expect(PaneTree.columns([]).sessions.isEmpty)
}

@Test func sideBySideGoesBackToWhatWasShowing() throws {
    var p = PaneSets()
    p.split(.right, session: "x", setID: "S")
    p.split(.down, session: "y", setID: "S")
    let before = p.current
    p.showSideBySide(["a", "b", "c"], focus: "c")
    #expect(panes(p.shown) == ["a", "b", "c"] && p.shown.focusedSession == "c")
    #expect(p.current == before && p.currentSetID == "S", "what was showing is kept")
    #expect(p.members == [["x", "y"]], "it isn't a set")
    // Focus, dividers and Equalize act on the columns.
    p.editShown { $0.focus(.left) }
    #expect(p.shown.focusedSession == "b" && p.current == before)
    p.editShown { $0.setRatio(at: [], to: 0.6) }
    #expect(widths(p.shown) != [200, 200, 200])
    p.equalize()
    #expect(widths(p.shown) == [200, 200, 200] && p.shown.focusedSession == "b")
    // It's never saved: the saved panes are what was showing.
    let data = try #require(p.encodedForSaving())
    let saved = try #require(PaneSets.decodeSaved(data)).panes
    #expect(saved.sideBySide == nil && saved.current == before)
    p.leaveSideBySide()
    #expect(p.shown == before)
}

@Test func choosingASessionInSideBySideFocusesIt() {
    var p = PaneSets()
    p.select(session: "x")
    p.showSideBySide(["a", "b"])
    p.select(session: "b")
    #expect(p.sideBySide != nil && p.shown.focusedSession == "b")
    // One that isn't there goes back first.
    p.select(session: "z")
    #expect(p.sideBySide == nil && p.shown.focusedSession == "z")
    p.showSideBySide(["a", "b"])
    p.split(.right, session: "n", setID: "S2")
    #expect(p.sideBySide == nil, "a split goes back first")
    p.showSideBySide(["a", "b"])
    p.showSet(containing: "n")
    #expect(p.sideBySide == nil)
    p.showSideBySide(["a"])
    #expect(p.sideBySide == nil, "one session isn't side by side")
}

@Test func closingAColumnKeepsTheRestEqual() {
    var p = PaneSets()
    p.showSideBySide(["a", "b", "c"], focus: "b")
    p.closeFocused()
    #expect(panes(p.shown) == ["a", "c"] && p.shown.focusedSession == "c" && widths(p.shown) == [300, 300])
    p.closeFocused()
    #expect(p.sideBySide == nil, "one left: back to what was showing")
    p.showSideBySide(["a", "b", "c"])
    p.keep(sessions: ["a", "c", "x"])
    #expect(panes(p.shown) == ["a", "c"] && widths(p.shown) == [300, 300], "a session that's gone loses its column")
    p.keep(sessions: ["a"])
    #expect(p.sideBySide == nil)
}

@Test func sideBySideShowsTheMarkedSessionsOrTheFanOuts() throws {
    let fan = try JSONDecoder().decode(SessionGroup.self, from: Data(#"""
        {"id":"fo","name":"fix login","kind":"fanout","fanout":{"prompt":"x","dir":"/w","runs":[{"session_id":"c"},{"session_id":"a"},{"session_id":"gone"}]}}
        """#.utf8))
    let other = SessionGroup(id: "api", name: "API", order: 1)
    func session(_ id: String, _ group: String?, archived: Bool = false) throws -> Session {
        var s = try makeSession(id: id, status: archived ? "archived" : "done")
        s.groupID = group
        return s
    }
    let a = try session("a", "fo"), b = try session("b", "fo"), c = try session("c", "fo")
    let old = try session("old", "fo", archived: true), d = try session("d", "api")
    let sessions = [a, b, c, old, d]
    func pick(marked: Set<String> = [], selected: Session? = nil, group: SessionGroup? = nil) -> [String] {
        SidebarLayout.sideBySide(marked: marked, selected: selected, group: group, sessions: sessions, groups: [fan, other])
    }
    #expect(pick(group: fan) == ["c", "a", "b"], "in the order the prompt ran in them; archived ones left out")
    #expect(pick(selected: a) == ["c", "a", "b"], "a session in the fan-out")
    #expect(pick(marked: ["d", "a"], selected: a) == ["a", "d"], "two or more marked: those, in the list's order")
    #expect(pick(marked: ["d"], selected: a) == ["c", "a", "b"], "one marked isn't enough")
    #expect(pick(selected: d).isEmpty && pick(group: other).isEmpty && pick().isEmpty)
    #expect(pick(marked: ["a", "old"]).isEmpty, "an archived session doesn't count")
}

@Test func thePaletteOffersSideBySide() {
    var state = PaletteState()
    #expect(!Palette.entries(state).contains { $0.action == .sideBySide })
    state.sideBySideCount = 3
    let entry = Palette.entries(state).first { $0.action == .sideBySide }
    #expect(entry?.title == "Side by side (3 sessions)" && entry?.shortcut == "⌃⌘B")
    state.sideBySide = true
    #expect(Palette.entries(state).first { $0.action == .sideBySide }?.title == "Leave side by side")
}

@Test func withoutSideBySideTheEditsActOnThePanes() {
    var p = PaneSets()
    p.split(.right, session: "x", setID: "S")
    p.split(.right, session: "y", setID: "S")
    p.editShown { $0.setRatio(at: [], to: 0.7) }
    #expect(widths(p.current) != [300, 300])
    p.editShown { $0.focus(.left) }
    #expect(p.current.focusedSession == "x")
    p.equalize()
    #expect(widths(p.current) == [300, 300] && p.shown == p.current)
}

// The sidebar's menus offer Leave Side by Side while it shows: the store follows
// the panes.
@MainActor @Test func theStoreKnowsWhenSideBySideShows() throws {
    try isolateFromTheRealDaemon()
    let store = SessionStore()
    var sets = PaneSets()
    store.reflect(selected: nil, visible: [], closed: [], sideBySide: sets.sideBySide != nil)
    #expect(!store.showsSideBySide)
    sets.showSideBySide(["a", "b"], focus: nil)
    store.reflect(selected: sets.shown.focusedSession, visible: sets.shown.visibleSessions, closed: [], sideBySide: sets.sideBySide != nil)
    #expect(store.showsSideBySide)
    sets.leaveSideBySide()
    store.reflect(selected: nil, visible: [], closed: [], sideBySide: sets.sideBySide != nil)
    #expect(!store.showsSideBySide)
}
