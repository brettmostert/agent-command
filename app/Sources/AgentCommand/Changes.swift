import Foundation
import Observation

/// What a session's files are compared with (gitdiff.Uncommitted and Branch).
nonisolated enum ChangesCompare: String, CaseIterable, Sendable {
    case uncommitted, branch

    var title: String { self == .branch ? "Branch" : "Uncommitted" }
    var help: String {
        self == .branch
            ? "Everything since the branch left the default branch, with what isn't committed yet"
            : "Staged, unstaged and new files, compared with the last commit"
    }
}

/// One line of a diff (gitdiff.DiffLine). It's sent back as it came, to ask
/// about it.
nonisolated struct DiffLine: Codable, Equatable, Sendable {
    /// context, add, delete or note.
    let kind: String
    /// Its numbers in the file before and after; nil for a line that isn't there.
    var old: Int?
    var new: Int?
    let text: String
}

/// A block of changes, with the lines around them.
nonisolated struct DiffHunk: Decodable, Equatable, Sendable {
    let header: String
    let lines: [DiffLine]
}

/// A changed file (gitdiff.ChangedFile): its hunks only when it's asked for.
nonisolated struct ChangedFile: Decodable, Equatable, Identifiable, Sendable {
    let path: String
    var oldPath = ""
    var status = ""
    var untracked = false
    var added = 0
    var removed = 0
    var binary = false
    var hunks: [DiffHunk] = []
    var truncated = false

    var id: String { path }

    enum CodingKeys: String, CodingKey {
        case path, status, untracked, added, removed, binary, hunks, truncated
        case oldPath = "old_path"
    }

    init(path: String, oldPath: String = "", status: String = "modified", untracked: Bool = false, added: Int = 0,
         removed: Int = 0, binary: Bool = false, hunks: [DiffHunk] = [], truncated: Bool = false) {
        self.path = path
        self.oldPath = oldPath
        self.status = status
        self.untracked = untracked
        self.added = added
        self.removed = removed
        self.binary = binary
        self.hunks = hunks
        self.truncated = truncated
    }

    /// The daemon leaves out what isn't set.
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        path = try c.decode(String.self, forKey: .path)
        oldPath = try c.decodeIfPresent(String.self, forKey: .oldPath) ?? ""
        status = try c.decodeIfPresent(String.self, forKey: .status) ?? ""
        untracked = try c.decodeIfPresent(Bool.self, forKey: .untracked) ?? false
        added = try c.decodeIfPresent(Int.self, forKey: .added) ?? 0
        removed = try c.decodeIfPresent(Int.self, forKey: .removed) ?? 0
        binary = try c.decodeIfPresent(Bool.self, forKey: .binary) ?? false
        hunks = try c.decodeIfPresent([DiffHunk].self, forKey: .hunks) ?? []
        truncated = try c.decodeIfPresent(Bool.self, forKey: .truncated) ?? false
    }

    var name: String { (path as NSString).lastPathComponent }
    /// Its folder, with the slash at its end; "" at the repo's root.
    var folder: String { String(path.dropLast(name.count)) }

    /// Its status in one letter.
    var mark: String {
        if untracked { return "?" }
        return ["added": "A", "modified": "M", "deleted": "D", "renamed": "R", "conflicted": "!"][status] ?? "•"
    }

    var statusText: String {
        (untracked ? "new, not in git yet" : status) + (oldPath.isEmpty ? "" : " from \(oldPath)")
    }

    /// Why it shows no lines; nil when it has some.
    var whyEmpty: String? {
        if !hunks.isEmpty { return nil }
        if binary { return "A binary file: its changes can't be shown." }
        if truncated { return "Too large to show." }
        if !oldPath.isEmpty { return "Renamed from \(oldPath), with no other changes." }
        return status == "modified" ? "Only the file's mode changed." : "An empty file."
    }
}

/// A session's changed files (ipc.Diff).
nonisolated struct SessionDiff: Decodable, Equatable, Sendable {
    var compare = ""
    var root = ""
    /// The branch checked out; "" for none.
    var branch = ""
    /// What it's compared with: HEAD, or the default branch.
    var base = ""
    var files: [ChangedFile] = []
    /// There are more files than these.
    var truncated = false

    enum CodingKeys: String, CodingKey { case compare, root, branch, base, files, truncated }

    init(compare: String = "", root: String = "", branch: String = "", base: String = "", files: [ChangedFile] = [], truncated: Bool = false) {
        self.compare = compare
        self.root = root
        self.branch = branch
        self.base = base
        self.files = files
        self.truncated = truncated
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        compare = try c.decodeIfPresent(String.self, forKey: .compare) ?? ""
        root = try c.decodeIfPresent(String.self, forKey: .root) ?? ""
        branch = try c.decodeIfPresent(String.self, forKey: .branch) ?? ""
        base = try c.decodeIfPresent(String.self, forKey: .base) ?? ""
        files = try c.decodeIfPresent([ChangedFile].self, forKey: .files) ?? []
        truncated = try c.decodeIfPresent(Bool.self, forKey: .truncated) ?? false
    }

    /// "fix-login since origin/main", or the branch.
    var summary: String {
        let name = branch.isEmpty ? "detached" : branch
        return compare == ChangesCompare.branch.rawValue && !base.isEmpty ? "\(name) since \(base)" : name
    }
}

/// Asks for a session's changed files, or with a path one file's hunks
/// (ipc.DiffRequest).
nonisolated struct DiffRequest: Encodable, Equatable, Sendable {
    var host: String?
    var id: String
    var compare: String
    var path: String?
}

/// Asks a session's agent to explain a changed file, or some lines of its
/// diff (ipc.ExplainRequest).
nonisolated struct ExplainRequest: Encodable, Equatable, Sendable {
    var host: String?
    var id: String
    var compare: String
    var path: String
    var lines: [DiffLine]?
}

/// What the changes panel keeps while the app runs, and between runs: whether
/// it's open, its sizes, and what it compares with (until the app quits).
@Observable @MainActor
final class ChangesPanelState {
    var isOpen: Bool { didSet { defaults.set(isOpen, forKey: "changes.open") } }
    /// The panel's width, and its file list's height.
    @ObservationIgnored var width: Double { didSet { defaults.set(width, forKey: "changes.width") } }
    var filesHeight: Double { didSet { defaults.set(filesHeight, forKey: "changes.filesHeight") } }
    var compare = ChangesCompare.uncommitted
    @ObservationIgnored private let defaults: UserDefaults

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        isOpen = defaults.bool(forKey: "changes.open")
        width = defaults.object(forKey: "changes.width") as? Double ?? 480
        filesHeight = defaults.object(forKey: "changes.filesHeight") as? Double ?? 180
    }
}

/// A session's changes, as the panel shows them: the files, and the chosen
/// one's diff. It reads them again every few seconds while it shows, and keeps
/// your place.
@Observable @MainActor
final class ChangesModel {
    let session: Target
    /// The changed files; nil until the first answer.
    private(set) var diff: SessionDiff?
    /// The chosen file, with its hunks.
    private(set) var file: ChangedFile?
    private(set) var path = ""
    private(set) var compare: ChangesCompare
    /// Why the last read failed, until one works.
    private(set) var problem: String?

    private let fetch: @Sendable (DiffRequest) async throws -> SessionDiff
    private let every: Duration
    /// Whether anyone can see it: it isn't read otherwise.
    private let isVisible: () -> Bool
    private var asked = 0
    private var following: Task<Void, Never>?

    init(session: Target, compare: ChangesCompare = .uncommitted, every: Duration = .seconds(2),
         isVisible: @escaping () -> Bool = { true },
         fetch: @escaping @Sendable (DiffRequest) async throws -> SessionDiff) {
        self.session = session
        self.compare = compare
        self.every = every
        self.isVisible = isVisible
        self.fetch = fetch
    }

    func start() {
        following?.cancel()
        following = Task { [weak self, every] in
            while !Task.isCancelled {
                if self?.isVisible() == true { await self?.read() }
                try? await Task.sleep(for: every)
            }
        }
    }

    func stop() {
        following?.cancel()
        following = nil
        asked += 1 // an answer on its way is left
    }

    func setCompare(_ next: ChangesCompare) async {
        guard next != compare else { return }
        compare = next
        diff = nil
        file = nil
        await read()
    }

    func choose(_ next: String) async {
        guard next != path else { return }
        path = next
        file = nil
        await read()
    }

    /// Chooses the file by that many places down the list.
    func step(_ by: Int) async {
        guard let files = diff?.files, !files.isEmpty else { return }
        let at = files.firstIndex { $0.path == path } ?? 0
        await choose(files[min(max(at + by, 0), files.count - 1)].path)
    }

    /// Reads the files, then the chosen one: the first when it's gone. What
    /// hasn't changed isn't set, so it isn't drawn again.
    func read() async {
        asked += 1
        let mine = asked
        var request = DiffRequest(host: session.host, id: session.id, compare: compare.rawValue)
        do {
            let next = try await fetch(request)
            guard mine == asked else { return }
            if next != diff { diff = next }
            if !next.files.contains(where: { $0.path == path }) {
                path = next.files.first?.path ?? ""
                file = nil
            }
            if !path.isEmpty {
                request.path = path
                let one = try await fetch(request).files.first
                guard mine == asked else { return }
                if one != file { file = one }
            }
            if problem != nil { problem = nil }
        } catch {
            guard mine == asked else { return }
            problem = error.localizedDescription
            // Not a repo, or nothing to compare with: what was there isn't true now.
            if (error as? DaemonError)?.code == "not_supported" {
                diff = nil
                file = nil
            }
        }
    }

    /// The request to explain the chosen file, another one, or lines of the chosen one.
    func explaining(_ path: String, _ lines: [DiffLine]? = nil) -> ExplainRequest {
        ExplainRequest(host: session.host, id: session.id, compare: compare.rawValue, path: path, lines: lines)
    }
}

/// A file's diff as one text, and which of its characters are which line: what
/// the text view shows, and what a selection in it means.
nonisolated struct DiffText: Equatable {
    struct Row: Equatable {
        /// Its characters in the text, without the newline (UTF-16, as NSRange).
        let range: NSRange
        let hunk: Int
        /// nil for a hunk's header.
        let line: DiffLine?
    }

    private(set) var text = ""
    private(set) var rows: [Row] = []

    init(_ file: ChangedFile) {
        var at = 0
        func add(_ s: String, _ hunk: Int, _ line: DiffLine?) {
            // A line of the diff is one line of text, whatever it has in it.
            let s = String(s.map { $0.isNewline ? " " : $0 })
            let length = s.utf16.count
            rows.append(Row(range: NSRange(location: at, length: length), hunk: hunk, line: line))
            text += s + "\n"
            at += length + 1
        }
        for (i, hunk) in file.hunks.enumerated() {
            add(hunk.header, i, nil)
            for line in hunk.lines { add(line.text, i, line) }
        }
    }

    /// The row with the character at a place in the text.
    func row(at index: Int) -> Int? {
        var low = 0, high = rows.count - 1
        while low <= high {
            let mid = (low + high) / 2
            let r = rows[mid].range
            if index < r.location { high = mid - 1 } else if index > NSMaxRange(r) { low = mid + 1 } else { return mid }
        }
        return nil
    }

    /// The lines a selection touches.
    func lines(in selection: NSRange) -> [DiffLine] {
        guard selection.length > 0 else { return [] }
        return rows.compactMap { row in
            // The newline counts, so an empty line in the selection does too.
            let whole = NSRange(location: row.range.location, length: row.range.length + 1)
            return NSIntersectionRange(whole, selection).length > 0 ? row.line : nil
        }
    }

    /// The lines of the block at a place in the text.
    func block(at index: Int) -> [DiffLine] {
        guard let row = row(at: index) else { return [] }
        return rows.compactMap { $0.hunk == rows[row].hunk ? $0.line : nil }
    }
}
