import Foundation
import Testing

@testable import AgentCommand

// A session's two ids show over its pane, the last 8 characters of each, and
// its menus copy them whole: acmd's, and its agent's once a hook has given it.

private func session(_ extra: [String: Any]) throws -> Session {
    var fields: [String: Any] = ["id": "01M9DE8EDC711N02TSC8G8TDYT", "name": "s", "cwd": "/w", "status": "done", "kind": "hosted",
                                 "unseen": false, "harness_kind": "claude", "harness_id": "", "claude_session_id": ""]
    fields.merge(extra) { $1 }
    return try JSONDecoder().decode(Session.self, from: JSONSerialization.data(withJSONObject: fields))
}

@Test func theBarShowsAnIDsLastEightCharacters() {
    #expect(IDTag.short("01M9DE8EDC711N02TSC8G8TDYT") == "c8g8tdyt")
    #expect(IDTag.short("dfe29c8c-9eaf-4883-8ccf-7cd809307ef4") == "09307ef4")
    #expect(IDTag.short("abc") == "abc")
}

@MainActor @Test func anAgentsIDIsNamedForItsHarness() throws {
    #expect(try session([:]).agentID == nil, "no hook yet")
    let claude = try #require(try session(["claude_session_id": "dfe29c8c-9eaf-4883-8ccf-7cd809307ef4"]).agentID)
    #expect(claude.id == "dfe29c8c-9eaf-4883-8ccf-7cd809307ef4" && claude.agent.idLabel == "claude" && claude.agent.idMenuTitle == "Claude Session ID")
    let agy = try #require(try session(["harness_kind": "antigravity", "claude_session_id": "conv-1"]).agentID)
    #expect(agy.agent.idLabel == "agy" && agy.agent.idMenuTitle == "Antigravity Conversation ID")
}

@MainActor @Test func thePaletteCopiesTheSessionID() throws {
    let s = try session([:])
    let entries = Palette.entries(PaletteState(targets: [s]))
    #expect(entries.contains { $0.title == "Copy session ID" && $0.action == PaletteAction.copy(s.id) })
}
