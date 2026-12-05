import Foundation
import Testing

@testable import AgentCommand

/// The daemon's transcript, as a test serves it: it records what it was asked.
private nonisolated final class FakeTranscript: @unchecked Sendable {
    private let lock = NSLock()
    private var _asked: [TranscriptRequest] = []
    private var answer: (TranscriptRequest) throws -> TranscriptPage

    init(_ answer: @escaping (TranscriptRequest) throws -> TranscriptPage) { self.answer = answer }

    var asked: [TranscriptRequest] { lock.withLock { _asked } }

    func answer(with next: @escaping (TranscriptRequest) throws -> TranscriptPage) {
        lock.withLock { answer = next }
    }

    func fetch(_ r: TranscriptRequest) throws -> TranscriptPage {
        try lock.withLock {
            _asked.append(r)
            return try answer(r)
        }
    }
}

private func entry(_ seq: Int, _ kind: String, _ text: String = "", tool: String = "", toolID: String = "",
                   error: Bool = false, at: TimeInterval? = nil) -> TranscriptEntry {
    TranscriptEntry(seq: seq, kind: kind, text: text, tool: tool, toolID: toolID, error: error,
                    time: at == nil ? nil : Date(timeIntervalSince1970: 1_800_000_000 + at!))
}

@MainActor
private func model(_ fake: FakeTranscript, host: String = "") -> TranscriptModel {
    TranscriptModel(title: "api", session: Target(host: host, id: "s1"), every: .milliseconds(5)) { try fake.fetch($0) }
}

private struct Gone: LocalizedError {
    var errorDescription: String? { "the daemon isn't running" }
}

@Suite @MainActor
struct TranscriptModelTests {
    @Test func itOpensOnTheNewestEntriesWithEachToolsResult() async {
        let fake = FakeTranscript { _ in
            TranscriptPage(conversation: "c1", entries: [
                entry(4, "result", "orphan", toolID: "t0"),
                entry(5, "prompt", "fix it"),
                entry(6, "tool", tool: "Bash", toolID: "t1"),
                entry(7, "result", "boom", toolID: "t1", error: true),
                entry(8, "tool", tool: "Read", toolID: "t2"),
                entry(9, "from-a-newer-acmd", "?"),
            ], nextCursor: "o4", end: 10)
        }
        let m = model(fake, host: "studio")
        await m.loadNewest()
        #expect(m.loaded && m.older == "o4" && m.problem == nil)
        #expect(m.rows.map(\.id) == [5, 6, 8])
        #expect(m.rows[1].result?.text == "boom" && m.rows[1].result?.error == true)
        #expect(m.rows[2].result == nil) // still running
        #expect(fake.asked == [TranscriptRequest(host: "studio", id: "s1", limit: TranscriptModel.pageSize)])
    }

    @Test func olderEntriesComeInAboveAndFindTheirResults() async {
        let fake = FakeTranscript { r in
            if r.cursor == "o2" {
                return TranscriptPage(conversation: "c1", entries: [entry(0, "prompt", "first"), entry(1, "tool", tool: "Bash", toolID: "t0")])
            }
            return TranscriptPage(conversation: "c1", entries: [entry(2, "result", "ok", toolID: "t0"), entry(3, "reply", "done")],
                                  nextCursor: "o2", end: 4)
        }
        let m = model(fake)
        await m.loadNewest()
        #expect(m.rows.map(\.id) == [3])
        await m.loadOlder()
        #expect(m.rows.map(\.id) == [0, 1, 3] && m.rows[1].result?.text == "ok")
        #expect(m.older.isEmpty)
        await m.loadOlder() // none left: it doesn't ask
        #expect(fake.asked.count == 2 && fake.asked[1].cursor == "o2")
    }

    @Test func itFollowsTheSessionAndStartsOverOnANewConversation() async {
        let fake = FakeTranscript { _ in TranscriptPage(conversation: "c1", entries: [entry(0, "prompt", "go")], end: 1) }
        let m = model(fake)
        await m.loadNewest()
        let opened = m.grew
        fake.answer { _ in TranscriptPage(conversation: "c1", end: 1) }
        await m.follow()
        #expect(m.grew == opened && fake.asked.last?.after == 1)

        fake.answer { _ in TranscriptPage(conversation: "c1", entries: [entry(1, "tool", tool: "Bash", toolID: "t1"),
                                                                       entry(2, "result", "ok", toolID: "t1")], end: 3) }
        await m.follow()
        #expect(m.grew == opened + 1 && m.rows.map(\.id) == [0, 1] && m.rows[1].result?.text == "ok")
        m.toggle(m.rows[1])
        #expect(m.expanded == [1])

        // /clear: a new conversation, read from its newest entries.
        fake.answer { r in
            r.after == nil ? TranscriptPage(conversation: "c2", entries: [entry(0, "prompt", "again")], end: 1)
                : TranscriptPage(conversation: "c2", end: 1)
        }
        await m.follow()
        #expect(m.rows.map(\.entry.text) == ["again"] && m.expanded.isEmpty)
        #expect(fake.asked.suffix(2).map(\.after) == [3, nil])
    }

    @Test func itKnowsTheSessionsSubAgentsAndWhichToolStartedEach() async {
        let started = Subagent(id: "a1", description: "Look at auth", status: "running", toolID: "t1")
        let fake = FakeTranscript { _ in
            TranscriptPage(conversation: "c1", entries: [entry(0, "tool", tool: "Agent", toolID: "t1"),
                                                         entry(1, "tool", tool: "Bash", toolID: "t2")],
                           end: 2, subagents: [started])
        }
        let m = model(fake)
        await m.loadNewest()
        #expect(m.subagents == [started])
        #expect(m.subagent(of: m.rows[0]) == started && m.subagent(of: m.rows[1]) == nil)

        var done = started
        done.status = "done"
        fake.answer { _ in TranscriptPage(conversation: "c1", end: 2, subagents: [done]) }
        await m.follow()
        #expect(m.subagents == [done] && m.subagent(of: m.rows[0])?.status == "done")
    }

    @Test func aSubAgentsWindowAsksForItsTranscript() async {
        let fake = FakeTranscript { _ in TranscriptPage(conversation: "a1", entries: [entry(0, "prompt", "look")], end: 1) }
        let m = TranscriptModel(title: "Look at auth", session: Target(host: "", id: "s1"), agent: "Sub-agent", subagent: "a1") {
            try fake.fetch($0)
        }
        await m.loadNewest()
        await m.follow()
        #expect(m.rows.map(\.entry.text) == ["look"] && m.subagents.isEmpty)
        #expect(fake.asked.map(\.agent) == ["a1", "a1"])
    }

    @Test func itGroupsEachTurnsToolsUnderItsPrompt() async {
        let fake = FakeTranscript { _ in
            TranscriptPage(conversation: "c1", entries: [
                entry(0, "tool", tool: "Read", toolID: "t0"), // the top of a turn whose prompt is further up
                entry(1, "reply", "and so"),
                entry(2, "prompt", "fix it"),
                entry(3, "reply", "Looking."),
                entry(4, "tool", tool: "Bash", toolID: "t1"),
                entry(5, "result", "boom", toolID: "t1", error: true),
                entry(6, "tool", tool: "Read", toolID: "t2"),
                entry(7, "reply", "Fixed."),
                entry(8, "note", "Interrupted"),
                entry(9, "prompt", "thanks"),
            ], end: 10)
        }
        let m = model(fake)
        await m.loadNewest()
        #expect(m.turns.map(\.id) == [0, 2, 9])
        #expect(m.turns[0].prompt == nil && m.turns[0].tools.map(\.id) == [0] && m.turns[0].said.map(\.id) == [1])
        let fix = m.turns[1]
        #expect(fix.prompt?.text == "fix it" && fix.tools.map(\.id) == [4, 6] && fix.said.map(\.id) == [3, 7, 8])
        #expect(fix.failed == 1 && fix.running == 1)
        #expect(m.turns[2].tools.isEmpty && m.turns[2].said.isEmpty)

        m.toggle(fix)
        #expect(m.openTurns == [2])
        m.toggle(fix)
        #expect(m.openTurns.isEmpty)
    }

    @Test func aTurnSaysHowLongItsToolsRan() async {
        let fake = FakeTranscript { _ in
            TranscriptPage(conversation: "c1", entries: [
                entry(0, "prompt", "go", at: 0),
                entry(1, "tool", tool: "Bash", toolID: "t1", at: 5),
                entry(2, "result", "ok", toolID: "t1", at: 50),
                entry(3, "tool", tool: "Read", toolID: "t2", at: 60),
                entry(4, "result", "x", toolID: "t2", at: 135),
                entry(5, "prompt", "again", at: 200),
                entry(6, "tool", tool: "Bash", toolID: "t3", at: 210), // still running
                entry(7, "prompt", "no times"),
                entry(8, "tool", tool: "Bash", toolID: "t4"),
            ], end: 9)
        }
        let m = model(fake)
        await m.loadNewest()
        #expect(m.turns.map(\.toolTime) == [130, 0, nil])
    }

    @Test func timesAreWrittenForTheDayTheyreOn() {
        var calendar = Calendar(identifier: .gregorian)
        calendar.timeZone = TimeZone(identifier: "UTC")!
        let now = Date(timeIntervalSince1970: 1_796_464_800) // Sat 5 Dec 2026 10:00 UTC
        #expect(TranscriptTime.stamp(now.addingTimeInterval(-3600), now: now, calendar: calendar) == "09:00")
        #expect(TranscriptTime.stamp(now.addingTimeInterval(-86_400 * 2), now: now, calendar: calendar) == "3 Dec 10:00")
        #expect(TranscriptTime.stamp(now.addingTimeInterval(-86_400 * 365), now: now, calendar: calendar) == "5 Dec 2025 10:00")
        #expect(TranscriptTime.full(now.addingTimeInterval(5), calendar: calendar) == "Saturday 5 December 2026, 10:00:05")
        #expect([0.4, 45, 120, 130, 3600, 3900].map(TranscriptTime.span) == ["under 1s", "45s", "2m", "2m 10s", "1h", "1h 5m"])
    }

    @Test func aFailedReadSaysWhyUntilOneWorks() async {
        let fake = FakeTranscript { _ in throw Gone() }
        let m = model(fake)
        await m.loadNewest()
        #expect(!m.loaded && m.problem == "the daemon isn't running")
        fake.answer { _ in TranscriptPage() }
        await m.follow() // not loaded yet: it loads
        #expect(m.loaded && m.problem == nil && m.rows.isEmpty)
    }

    @Test func itStopsFollowingWhenStopped() async throws {
        let fake = FakeTranscript { _ in TranscriptPage(conversation: "c1", end: 0) }
        let m = model(fake)
        m.start()
        // It reads, then follows: wait for a few reads, however busy the machine.
        let deadline = ContinuousClock.now + .seconds(10)
        while fake.asked.count < 3 && ContinuousClock.now < deadline {
            try await Task.sleep(for: .milliseconds(5))
        }
        m.stop()
        let asked = fake.asked.count
        #expect(asked >= 3 && fake.asked.dropFirst().allSatisfy { $0.after == 0 })
        try await Task.sleep(for: .milliseconds(50))
        #expect(fake.asked.count <= asked + 1)
    }
}
