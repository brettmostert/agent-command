import Foundation
import Observation

/// One thing in a session's transcript (internal/transcript.Entry): a prompt,
/// a reply, a tool the agent ran, what a tool returned, or a note.
nonisolated struct TranscriptEntry: Decodable, Equatable, Identifiable, Sendable {
    let seq: Int
    let kind: String
    var text = ""
    /// A tool's name, and one line of what it was asked.
    var tool = ""
    var toolID = ""
    var summary = ""
    /// What a tool was given, as indented JSON.
    var input = ""
    /// A result is the tool failing.
    var error = false
    /// The text or input was cut: it was longer.
    var cut = false
    /// When it happened, if the agent said.
    var time: Date?

    var id: Int { seq }

    enum CodingKeys: String, CodingKey {
        case seq, kind, text, tool, summary, input, error, cut, time
        case toolID = "tool_id"
    }

    init(seq: Int, kind: String, text: String = "", tool: String = "", toolID: String = "", summary: String = "",
         input: String = "", error: Bool = false, cut: Bool = false, time: Date? = nil) {
        self.seq = seq
        self.kind = kind
        self.text = text
        self.tool = tool
        self.toolID = toolID
        self.summary = summary
        self.input = input
        self.error = error
        self.cut = cut
        self.time = time
    }

    /// The daemon leaves out what isn't set.
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        seq = try c.decode(Int.self, forKey: .seq)
        kind = try c.decode(String.self, forKey: .kind)
        text = try c.decodeIfPresent(String.self, forKey: .text) ?? ""
        tool = try c.decodeIfPresent(String.self, forKey: .tool) ?? ""
        toolID = try c.decodeIfPresent(String.self, forKey: .toolID) ?? ""
        summary = try c.decodeIfPresent(String.self, forKey: .summary) ?? ""
        input = try c.decodeIfPresent(String.self, forKey: .input) ?? ""
        error = try c.decodeIfPresent(Bool.self, forKey: .error) ?? false
        cut = try c.decodeIfPresent(Bool.self, forKey: .cut) ?? false
        time = try c.decodeIfPresent(String.self, forKey: .time).flatMap(Timestamps.date)
    }
}

/// A sub-agent a session's agent started (core.Subagent): Claude's Agent tool.
/// It has no terminal, only a transcript.
nonisolated struct Subagent: Decodable, Equatable, Identifiable, Sendable {
    let id: String
    /// What it was asked to do, and its type (general-purpose, Explore, ...).
    var description = ""
    var type = ""
    /// running, done or stopped, or one from a newer acmd.
    var status = ""
    /// The Agent call that started it, in its session's transcript.
    var toolID = ""

    enum CodingKeys: String, CodingKey {
        case id, description, type, status
        case toolID = "tool_id"
    }

    init(id: String, description: String = "", type: String = "", status: String = "", toolID: String = "") {
        self.id = id
        self.description = description
        self.type = type
        self.status = status
        self.toolID = toolID
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        id = try c.decode(String.self, forKey: .id)
        description = try c.decodeIfPresent(String.self, forKey: .description) ?? ""
        type = try c.decodeIfPresent(String.self, forKey: .type) ?? ""
        status = try c.decodeIfPresent(String.self, forKey: .status) ?? ""
        toolID = try c.decodeIfPresent(String.self, forKey: .toolID) ?? ""
    }

    /// What the sidebar and the window call it.
    var title: String { description.isEmpty ? "Sub-agent \(id)" : description }
    var isRunning: Bool { status == "running" }
}

/// A part of a session's transcript (ipc.Transcript).
nonisolated struct TranscriptPage: Decodable, Sendable {
    var conversation = ""
    var entries: [TranscriptEntry] = []
    /// Asks for the entries before these; "" at the start.
    var nextCursor = ""
    /// The seq the next entry will have.
    var end = 0
    /// The session's sub-agents, with its own transcript.
    var subagents: [Subagent] = []

    enum CodingKeys: String, CodingKey {
        case conversation, entries, end, subagents
        case nextCursor = "next_cursor"
    }

    init(conversation: String = "", entries: [TranscriptEntry] = [], nextCursor: String = "", end: Int = 0,
         subagents: [Subagent] = []) {
        self.conversation = conversation
        self.entries = entries
        self.nextCursor = nextCursor
        self.end = end
        self.subagents = subagents
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        conversation = try c.decodeIfPresent(String.self, forKey: .conversation) ?? ""
        entries = try c.decodeIfPresent([TranscriptEntry].self, forKey: .entries) ?? []
        nextCursor = try c.decodeIfPresent(String.self, forKey: .nextCursor) ?? ""
        end = try c.decodeIfPresent(Int.self, forKey: .end) ?? 0
        subagents = try c.decodeIfPresent([Subagent].self, forKey: .subagents) ?? []
    }
}

/// Asks for a part of a session's transcript (ipc.TranscriptRequest): a page
/// from the end, the page before cursor, or what came after an entry.
nonisolated struct TranscriptRequest: Encodable, Equatable, Sendable {
    var host: String?
    var id: String
    /// One of the session's sub-agents: its transcript instead.
    var agent: String?
    var after: Int?
    var limit: Int?
    var cursor: String?
}

/// A session's transcript, as its window shows it: your prompts, the agent's
/// replies, a line for each tool with what it returned, and notes. It opens on
/// the newest entries, loads older ones as you scroll up, and follows the
/// session while it's open.
@Observable @MainActor
final class TranscriptModel {
    /// A line of the window. A tool carries its result once it's in.
    struct Row: Identifiable, Equatable {
        let entry: TranscriptEntry
        var result: TranscriptEntry?
        var id: Int { entry.seq }
    }

    /// A prompt and what the agent did after it, until the next prompt: its
    /// tools, which the window folds into one line, and its replies and notes,
    /// in order. Entries before the first prompt shown make a turn with none.
    struct Turn: Identifiable, Equatable {
        /// The prompt's seq, or the first entry's.
        let id: Int
        var prompt: TranscriptEntry?
        var tools: [Row] = []
        var said: [Row] = []

        /// Tools that failed, and ones with no result yet.
        var failed: Int { tools.count { $0.result?.error == true } }
        var running: Int { tools.count { $0.result == nil } }

        /// How long its tools ran: from the first one starting to the last
        /// one's result, or the last start while one has none. nil when the
        /// agent gave no times.
        var toolTime: TimeInterval? {
            guard let first = tools.compactMap(\.entry.time).min() else { return nil }
            let ends = tools.flatMap { [$0.entry.time, $0.result?.time] }.compactMap { $0 }
            return ends.max().map { $0.timeIntervalSince(first) }
        }
    }

    /// The kinds of entry the window shows by themselves. A result goes with
    /// its tool, and a kind from a newer acmd isn't shown.
    static let shown: Set<String> = ["prompt", "reply", "tool", "note"]
    /// Entries asked for at once.
    static let pageSize = 200

    let title: String
    let session: Target
    /// What the agent is called in the window.
    let agent: String
    /// The sub-agent it shows, or nil for the session's own transcript.
    let subagentID: String?
    private let fetch: @Sendable (TranscriptRequest) async throws -> TranscriptPage
    private let every: Duration

    private(set) var rows: [Row] = []
    /// The cursor for older entries; "" when there are none.
    private(set) var older = ""
    /// Loaded at least once: an empty transcript says so, not "loading".
    private(set) var loaded = false
    /// Why the last read failed, until one works.
    private(set) var problem: String?
    /// The tools whose input and result are open.
    var expanded: Set<Int> = []
    /// The rows as turns, for the window.
    private(set) var turns: [Turn] = []
    /// The turns whose tools are listed, by id.
    var openTurns: Set<Int> = []
    /// Bumped when entries are added at the end, so the view can follow them.
    private(set) var grew = 0
    /// The session's sub-agents, as its own transcript last said.
    private(set) var subagents: [Subagent] = []

    private var entries: [Int: TranscriptEntry] = [:]
    private var conversation = ""
    private var end = 0
    private var loadingOlder = false
    private var following: Task<Void, Never>?

    init(title: String, session: Target, agent: String = "Claude", subagent: String? = nil, every: Duration = .seconds(1.5),
         fetch: @escaping @Sendable (TranscriptRequest) async throws -> TranscriptPage) {
        self.title = title
        self.session = session
        self.agent = agent
        self.subagentID = subagent
        self.every = every
        self.fetch = fetch
    }

    /// Reads the newest entries, then follows the session until stop.
    func start() {
        following?.cancel()
        following = Task { [weak self, every] in
            await self?.loadNewest()
            while !Task.isCancelled {
                try? await Task.sleep(for: every)
                if Task.isCancelled { return }
                await self?.follow()
            }
        }
    }

    func stop() {
        following?.cancel()
        following = nil
    }

    private var request: TranscriptRequest {
        TranscriptRequest(host: session.host, id: session.id, agent: subagentID)
    }

    /// The newest page, as the window opens or a new conversation starts.
    func loadNewest() async {
        var r = request
        r.limit = Self.pageSize
        guard let page = await read(r) else { return }
        entries = [:]
        expanded = []
        openTurns = []
        conversation = page.conversation
        older = page.nextCursor
        end = page.end
        subagents = page.subagents
        add(page.entries)
        loaded = true
        grew += 1
    }

    /// What came after the last entry. A new conversation starts over.
    func follow() async {
        guard loaded else { return await loadNewest() }
        var r = request
        r.after = end
        r.limit = Self.pageSize
        guard let page = await read(r) else { return }
        if page.conversation != conversation { return await loadNewest() }
        end = page.end
        if page.subagents != subagents { subagents = page.subagents }
        if !page.entries.isEmpty {
            add(page.entries)
            grew += 1
        }
    }

    /// The page before the oldest entry shown, once.
    func loadOlder() async {
        guard !older.isEmpty, !loadingOlder else { return }
        loadingOlder = true
        defer { loadingOlder = false }
        var r = request
        r.limit = Self.pageSize
        r.cursor = older
        let asked = conversation
        guard let page = await read(r), page.conversation == asked else { return }
        older = page.nextCursor
        add(page.entries)
    }

    /// The sub-agent a tool row started, if it started one.
    func subagent(of row: Row) -> Subagent? {
        guard row.entry.kind == "tool", !row.entry.toolID.isEmpty else { return nil }
        return subagents.first { $0.toolID == row.entry.toolID }
    }

    func toggle(_ turn: Turn) {
        if openTurns.contains(turn.id) { openTurns.remove(turn.id) } else { openTurns.insert(turn.id) }
    }

    func toggle(_ row: Row) {
        if expanded.contains(row.id) { expanded.remove(row.id) } else { expanded.insert(row.id) }
    }

    private func read(_ r: TranscriptRequest) async -> TranscriptPage? {
        do {
            let page = try await fetch(r)
            problem = nil
            return page
        } catch {
            problem = error.localizedDescription
            return nil
        }
    }

    private func add(_ new: [TranscriptEntry]) {
        for e in new { entries[e.seq] = e }
        var results: [String: TranscriptEntry] = [:]
        for e in entries.values where e.kind == "result" && !e.toolID.isEmpty { results[e.toolID] = e }
        rows = entries.values
            .filter { Self.shown.contains($0.kind) }
            .sorted { $0.seq < $1.seq }
            .map { Row(entry: $0, result: $0.kind == "tool" ? results[$0.toolID] : nil) }
        var turns: [Turn] = []
        for row in rows {
            if row.entry.kind == "prompt" {
                turns.append(Turn(id: row.id, prompt: row.entry))
                continue
            }
            if turns.isEmpty { turns.append(Turn(id: row.id)) }
            if row.entry.kind == "tool" { turns[turns.count - 1].tools.append(row) } else { turns[turns.count - 1].said.append(row) }
        }
        self.turns = turns
    }
}

/// How the transcript window writes times.
nonisolated enum TranscriptTime {
    /// 14:32 on the day it's now, "3 Dec 14:32" on another this year, and
    /// "3 Dec 2025 14:32" before that.
    static func stamp(_ date: Date, now: Date = .now, calendar: Calendar = .current) -> String {
        let f = DateFormatter()
        f.calendar = calendar
        f.timeZone = calendar.timeZone
        f.locale = Locale(identifier: "en_GB")
        if calendar.isDate(date, inSameDayAs: now) {
            f.dateFormat = "HH:mm"
        } else if calendar.component(.year, from: date) == calendar.component(.year, from: now) {
            f.dateFormat = "d MMM HH:mm"
        } else {
            f.dateFormat = "d MMM yyyy HH:mm"
        }
        return f.string(from: date)
    }

    /// The full date and time, to the second, for a tooltip.
    static func full(_ date: Date, calendar: Calendar = .current) -> String {
        let f = DateFormatter()
        f.calendar = calendar
        f.timeZone = calendar.timeZone
        f.locale = Locale(identifier: "en_GB")
        f.dateFormat = "EEEE d MMMM yyyy, HH:mm:ss"
        return f.string(from: date)
    }

    /// A span as "under 1s", "45s", "2m 10s" or "1h 5m".
    static func span(_ seconds: TimeInterval) -> String {
        let s = Int(seconds.rounded(.down))
        switch s {
        case ..<1: return "under 1s"
        case ..<60: return "\(s)s"
        case ..<3600: return s % 60 == 0 ? "\(s / 60)m" : "\(s / 60)m \(s % 60)s"
        default: return s % 3600 / 60 == 0 ? "\(s / 3600)h" : "\(s / 3600)h \(s % 3600 / 60)m"
        }
    }
}
