import Testing

@testable import AgentCommand

@Test @MainActor func takeOverListsSessionsWithATranscriptNewestFirst() throws {
    let old = try makeSession(id: "a1", name: "fix login", cwd: "/w/auth", transcript: "/p/a1.jsonl", lastEvent: "2026-12-01T09:00:00Z")
    let recent = try makeSession(id: "a2", name: "api docs", cwd: "/w/api", harness: "antigravity", transcript: "/brain/c/t.jsonl",
                                 lastEvent: "2026-12-09T09:00:00Z")
    let fresh = try makeSession(id: "a3", name: "no transcript yet")
    let shell = try makeSession(id: "t1", name: "shell", harness: "terminal", transcript: "/p/t1.jsonl")
    let remote = try makeSession(id: "r1", name: "on studio", transcript: "/s/r1.jsonl", host: "studio")
    let all = [old, recent, fresh, shell, remote]

    #expect(TakeOverChoice(all).sessions.map(\.id) == ["a2", "a1", "r1"], "a transcript, no terminals, newest first")
    #expect(TakeOverChoice(all, excluding: "a2", host: "").sessions.map(\.id) == ["a1"], "the taker's own host, not itself")
    #expect(TakeOverChoice(all, host: "studio").sessions.map(\.id) == ["r1"])
}

@Test @MainActor func takeOverSearchesByNameIdOrFolder() throws {
    let a = try makeSession(id: "a1", name: "fix login", cwd: "/w/auth", transcript: "/p/a1.jsonl")
    let b = try makeSession(id: "b2", name: "login page", cwd: "/w/web", transcript: "/p/b2.jsonl")
    var choice = TakeOverChoice([a, b])
    choice.setSearch("auth")
    #expect(choice.matches.map(\.id) == ["a1"], "by folder")
    choice.setSearch("login")
    #expect(choice.matches.count == 2)
    choice.move(1)
    #expect(choice.chosen?.id == choice.matches[1].id)
    choice.setSearch("b2")
    #expect(choice.chosen?.id == "b2", "by id, and a new search starts at the top")
    choice.setSearch("nothing")
    #expect(choice.chosen == nil)
}

@Test func aSessionsTranscriptPathCanBeCopied() throws {
    let hooked = try makeSession(id: "c1", name: "api", claude: "abc", transcript: "/p/abc.jsonl")
    #expect(hooked.transcriptPath == "/p/abc.jsonl" && hooked.canBeTakenOver)
    let entries = Palette.entries(PaletteState(targets: [hooked], sessions: [hooked], setMembers: []))
    #expect(entries.first { $0.title == "Copy transcript path" }?.action == .copy("/p/abc.jsonl"))
    let fresh = try makeSession(id: "c2")
    #expect(fresh.transcriptPath.isEmpty && !fresh.canBeTakenOver)
    #expect(!Palette.entries(PaletteState(targets: [fresh], sessions: [fresh])).contains { $0.title == "Copy transcript path" })
}

@Test func takeOverHasItsOwnShortcut() {
    #expect(KeyAction.takeOver.defaults == ["opt+cmd+o"])
}
