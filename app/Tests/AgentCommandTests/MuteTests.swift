import AppKit
import Foundation
import Testing

@testable import AgentCommand

private func session(_ id: String, group: String? = nil, host: String? = nil) throws -> Session {
    var s = try makeSession(id: id)
    s.groupID = group
    s.host = host
    return s
}

private func item(_ session: String, kind: String = "question") throws -> InboxItem {
    try JSONDecoder().decode(InboxItem.self, from: JSONSerialization.data(withJSONObject: [
        "id": 1, "session_id": session, "kind": kind, "state": "open",
    ] as [String: Any]))
}

private func notice(_ session: String) throws -> Notice {
    try JSONDecoder().decode(Notice.self, from: JSONSerialization.data(withJSONObject: [
        "seq": 1, "session_id": session, "kind": "waiting", "to": ["this-app"],
    ] as [String: Any]))
}

/// web holds api inside it; ops stands alone.
private let groups = [
    SessionGroup(id: "web", name: "web"), SessionGroup(id: "api", name: "api", parent: "web"), SessionGroup(id: "ops", name: "ops"),
]

@Test func nothingIsMutedToStartWith() throws {
    let list = MuteList()
    #expect(list.reason(session: try session("a", group: "web"), groups: groups) == nil)
    #expect(list.reason(group: groups[0], groups: groups) == nil)
}

@Test func aSessionMutedItselfSaysSo() throws {
    var list = MuteList()
    list.setSession("a", muted: true)
    #expect(list.reason(session: try session("a"), groups: groups) == .itself)
    #expect(list.reason(session: try session("b"), groups: groups) == nil, "only that session")
    list.setSession("a", muted: false)
    #expect(list.reason(session: try session("a"), groups: groups) == nil)
}

@Test func aMutedGroupMutesItsSessionsAndTheGroupsInsideIt() throws {
    var list = MuteList()
    list.setGroup("web", muted: true)
    #expect(list.reason(group: groups[0], groups: groups) == .itself)
    #expect(list.reason(group: groups[1], groups: groups) == .group, "api is inside web")
    #expect(list.reason(group: groups[2], groups: groups) == nil)
    #expect(list.reason(session: try session("a", group: "web"), groups: groups) == .group)
    #expect(list.reason(session: try session("b", group: "api"), groups: groups) == .group, "through api to web")
    #expect(list.reason(session: try session("c", group: "ops"), groups: groups) == nil)
    #expect(list.reason(session: try session("d"), groups: groups) == nil, "in no group")
}

@Test func aSessionMutedItselfStaysMutedWhenItsGroupIsUnmuted() throws {
    var list = MuteList()
    list.setGroup("web", muted: true)
    list.setSession("a", muted: true)
    #expect(list.reason(session: try session("a", group: "web"), groups: groups) == .itself)
    list.setGroup("web", muted: false)
    #expect(list.reason(session: try session("a", group: "web"), groups: groups) == .itself)
    #expect(list.reason(session: try session("b", group: "web"), groups: groups) == nil)
}

@Test func aHostsGroupIsToldApartFromThisMacsGroupOfTheSameID() throws {
    var list = MuteList()
    list.setGroup(SessionGroup.key("studio", "web"), muted: true)
    let all = groups + [SessionGroup(id: "web", name: "web", host: "studio")]
    #expect(list.reason(session: try session("a", group: "web"), groups: all) == nil, "this Mac's web")
    #expect(list.reason(session: try session("b", group: "web", host: "studio"), groups: all) == .group)
}

@Test func aGroupThatsGoneStillMutesBySessionKey() throws {
    var list = MuteList()
    list.setGroup("web", muted: true)
    #expect(list.reason(session: try session("a", group: "web"), groups: []) == .group, "the key alone is enough")
}

@Test func theListIsKeptForNextTime() throws {
    let defaults = try #require(UserDefaults(suiteName: "acmd.tests.\(UUID().uuidString)"))
    #expect(MuteList.load(defaults) == MuteList())
    var list = MuteList()
    list.setSession("a", muted: true)
    list.setGroup("web", muted: true)
    list.save(defaults)
    #expect(MuteList.load(defaults) == list)
}

@Test func aMutedSessionsItemsDontOpenThePopup() throws {
    let items = [try item("a"), try item("b"), try item("c", kind: "done")]
    #expect(PopupController.opener(items, opens: .needsYou, isMuted: { _ in false })?.sessionID == "a")
    #expect(PopupController.opener(items, opens: .needsYou, isMuted: { $0 == "a" })?.sessionID == "b")
    #expect(PopupController.opener(items, opens: .needsYou, isMuted: { $0 != "c" }) == nil, "c's done doesn't open it anyway")
    #expect(PopupController.opener(items, opens: .everything, isMuted: { $0 != "c" })?.sessionID == "c")
}

@MainActor
@Test func aMutedSessionPostsNoBanner() throws {
    let n = AppNotifier()
    n.clientID = "this-app"
    #expect(n.shouldShow(try notice("a")))
    n.isMuted = { $0 == "a" }
    #expect(!n.shouldShow(try notice("a")))
    #expect(n.shouldShow(try notice("b")))
}

extension UsesSharedSpeech {
    @Suite @MainActor
    struct MuteStoreTests {
        private func store() throws -> SessionStore {
            _ = NSApplication.shared
            let s = SessionStore()
            s.defaults = try #require(UserDefaults(suiteName: "acmd.tests.\(UUID().uuidString)"))
            s.muted = MuteList()
            s.sessions = [try session("a", group: "web"), try session("b", group: "api"), try session("c")]
            s.groups = groups
            return s
        }

        @Test func mutingSessionsKeepsThemMuted() throws {
            let s = try store()
            s.setMuted(["a", "c"], true)
            #expect(s.isMuted(sessionID: "a") && s.isMuted(sessionID: "c") && !s.isMuted(sessionID: "b"))
            #expect(MuteList.load(s.defaults).sessions == ["a", "c"], "kept for next time")
            s.setMuted(["a"], false)
            #expect(!s.isMuted(sessionID: "a"))
        }

        @Test func mutingAGroupMutesWhatsInIt() throws {
            let s = try store()
            s.setGroupMuted("web", true)
            #expect(s.isMuted(sessionID: "a") && s.isMuted(sessionID: "b") && !s.isMuted(sessionID: "c"))
            #expect(s.muteReason(s.sessions[1]) == .group)
            #expect(s.muteReason(groups[1]) == .group)
            s.setGroupMuted("web", false)
            #expect(!s.isMuted(sessionID: "a"))
        }

        @Test func anUnknownSessionIsntMuted() throws {
            let s = try store()
            #expect(!s.isMuted(sessionID: "gone"))
        }

        @Test func deletingAGroupForgetsItsMute() throws {
            let s = try store()
            s.setGroupMuted("ops", true)
            s.deleteGroup("ops")
            #expect(s.muted.groups.isEmpty)
        }
    }
}

@Test func thePaletteMutesAndUnmutesTheSession() throws {
    let a = try session("a", group: "web")
    var state = PaletteState(targets: [a], groups: groups)
    let section = "\(a.harnessTitle) session"
    #expect(Palette.entries(state).first { $0.section == section && $0.title == "Mute" }?.action == .setMuted([a], true))
    state.muted.setSession("a", muted: true)
    #expect(Palette.entries(state).first { $0.section == section && $0.title == "Unmute" }?.action == .setMuted([a], false))
    state.muted = MuteList(groups: ["web"])
    #expect(!Palette.entries(state).contains { $0.section == section && ["Mute", "Unmute"].contains($0.title) },
            "its group mutes it: unmuting the group is what helps")
}

@Test func thePaletteMutesSeveralSessionsUnlessAllAreMuted() throws {
    let a = try session("a"), b = try session("b")
    var state = PaletteState(targets: [a, b])
    #expect(Palette.entries(state).first { $0.section == "2 sessions" && $0.title == "Mute" }?.action == .setMuted([a, b], true))
    state.muted.setSession("a", muted: true)
    #expect(Palette.entries(state).contains { $0.section == "2 sessions" && $0.title == "Mute" }, "b isn't muted yet")
    state.muted.setSession("b", muted: true)
    #expect(Palette.entries(state).first { $0.section == "2 sessions" && $0.title == "Unmute" }?.action == .setMuted([a, b], false))
}

@Test func thePaletteMutesAndUnmutesTheGroup() throws {
    var state = PaletteState(groups: groups, group: groups[0])
    #expect(Palette.entries(state).first { $0.title == "Mute web" }?.action == .setGroupMuted("web", true))
    state.muted.setGroup("web", muted: true)
    #expect(Palette.entries(state).first { $0.title == "Unmute web" }?.action == .setGroupMuted("web", false))
    state.group = groups[1]
    #expect(!Palette.entries(state).contains { $0.title.hasSuffix(" api") && $0.title.contains("ute") }, "web mutes api")
}
