import Foundation
import Testing

@testable import AgentCommand

// ⌥⌘N with two or more sessions marked fans them out: each moves into the
// fan-out and is sent its prompt in its own folder. One that can't take a
// prompt now is shown, with why, and left out.

private func session(_ id: String, _ extra: [String: Any] = [:]) throws -> Session {
    var fields: [String: Any] = ["id": id, "name": id, "cwd": "/w/" + id, "status": "done", "kind": "hosted", "unseen": false,
                                 "harness_kind": "claude", "harness_id": "", "claude_session_id": ""]
    fields.merge(extra) { $1 }
    return try JSONDecoder().decode(Session.self, from: JSONSerialization.data(withJSONObject: fields))
}

@MainActor @Test func aFanOutOfMarkedSessionsLeavesOutTheOnesThatCantTakeAPrompt() throws {
    let marked = [
        try session("a"), try session("busy", ["status": "busy"]), try session("b", ["status": "paused", "harness_kind": "antigravity"]),
        try session("shell", ["harness_kind": "terminal"]), try session("away", ["host": "studio"]),
        try session("asking", ["status": "waiting"]), try session("new", ["status": "starting"]), try session("theirs", ["kind": "followed"]),
    ]
    var draft = FanOutDraft(marked: marked)
    #expect(draft.isFromSessions && !draft.isNew && !draft.worktree)
    #expect(draft.memberIDs == ["a", "b"])
    #expect(draft.folder == "/w/a")
    #expect(draft.members.map(\.leftOut) == [nil, "it's busy", nil, "it's a terminal", "it runs on studio", "it's waiting for you",
                                             "it hasn't started yet", "acmd didn't start it, so it can't send it a prompt"])
    #expect(draft.problem(inRepo: false) == "Write the prompt.")
    draft.prompt = "Fix the login bug"
    #expect(draft.problem(inRepo: false) == nil)

    let request = draft.newRequest(inRepo: false, stateDir: "/state")
    #expect(request.sessions == ["a", "b"] && request.runs.isEmpty && request.prompt == "Fix the login bug" && request.dir.isEmpty && !request.worktree)
    let json = try #require(String(data: JSONEncoder().encode(request), encoding: .utf8))
    #expect(json.contains(#""sessions":["a","b"]"#))
    #expect(draft.addRequest == nil)
}

@MainActor @Test func aFanOutOfMarkedSessionsNeedsTwoThatCanTakeIt() throws {
    var draft = FanOutDraft(marked: [try session("a"), try session("busy", ["status": "busy"])])
    draft.prompt = "go"
    #expect(draft.problem(inRepo: false) == "Mark two or more sessions that can take a prompt.")
}

@Test func optionCommandNOpensTheFanOut() {
    #expect(KeyAction.newFanOut.defaults == ["opt+cmd+n"])
    #expect(KeyAction.newFanOut.section == .app)
}

@MainActor @Test func thePaletteFansOutTheMarkedSessions() {
    func fanOut(_ marked: Int) -> String? {
        Palette.entries(PaletteState(markedCount: marked)).first { $0.action == .newFanOut }?.title
    }
    #expect(fanOut(0) == "Fan-out…")
    #expect(fanOut(1) == "Fan-out…")
    #expect(fanOut(3) == "Fan out 3 marked sessions…")
}
