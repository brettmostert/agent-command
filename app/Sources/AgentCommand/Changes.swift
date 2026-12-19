import Foundation
import Observation

/// One line of a diff (gitdiff.DiffLine). It's sent back as it came, to ask
/// about it.
nonisolated struct DiffLine: Codable, Equatable, Sendable {
    /// context, add, delete or note.
    let kind: String
    /// Its numbers in the file before and after; nil for a line that isn't there.
    var old: Int?
    var new: Int?
    let text: String
    /// It's added or removed, and that isn't committed.
    var uncommitted: Bool?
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
    /// Some or all of its changes aren't committed.
    var uncommitted = false
    var added = 0
    var removed = 0
    var binary = false
    var hunks: [DiffHunk] = []
    var truncated = false

    var id: String { path }

    enum CodingKeys: String, CodingKey {
        case path, status, untracked, uncommitted, added, removed, binary, hunks, truncated
        case oldPath = "old_path"
    }

    init(path: String, oldPath: String = "", status: String = "modified", untracked: Bool = false, uncommitted: Bool = false,
         added: Int = 0, removed: Int = 0, binary: Bool = false, hunks: [DiffHunk] = [], truncated: Bool = false) {
        self.path = path
        self.oldPath = oldPath
        self.status = status
        self.untracked = untracked
        self.uncommitted = uncommitted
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
        uncommitted = try c.decodeIfPresent(Bool.self, forKey: .uncommitted) ?? false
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
        return ["added": "A", "modified": "M", "deleted": "D", "renamed": "R", "conflicted": "!", "reverted": "="][status] ?? "•"
    }

    var statusText: String {
        (untracked ? "new, not in git yet" : status) + (oldPath.isEmpty ? "" : " from \(oldPath)")
    }

    /// Why it shows no lines; nil when it has some.
    var whyEmpty: String? {
        if !hunks.isEmpty { return nil }
        if status == "reverted" { return "As it was again: what isn't committed undoes what the commits did." }
        if binary { return "A binary file: its changes can't be shown." }
        if truncated { return "Too large to show." }
        if !oldPath.isEmpty { return "Renamed from \(oldPath), with no other changes." }
        return status == "modified" ? "Only the file's mode changed." : "An empty file."
    }
}

/// A live git worktree of the session's repository (gitdiff.Worktree).
nonisolated struct DiffWorktree: Decodable, Equatable, Identifiable, Sendable {
    let path: String
    var branch = ""
    var current = false

    var id: String { path }

    enum CodingKeys: String, CodingKey { case path, branch, current }

    init(path: String, branch: String = "", current: Bool = false) {
        self.path = path
        self.branch = branch
        self.current = current
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        path = try c.decode(String.self, forKey: .path)
        branch = try c.decodeIfPresent(String.self, forKey: .branch) ?? ""
        current = try c.decodeIfPresent(Bool.self, forKey: .current) ?? false
    }

    var label: String {
        let b = branch.isEmpty ? "detached" : branch
        let name = (path as NSString).lastPathComponent
        let suffix = current ? " · this session" : ""
        return name.isEmpty ? b + suffix : "\(b) (\(name))\(suffix)"
    }
}

/// A session's changed files (ipc.Diff).
nonisolated struct SessionDiff: Decodable, Equatable, Sendable {
    var root = ""
    /// The branch checked out; "" for none.
    var branch = ""
    /// What it's compared with: the default branch, HEAD when there's no
    /// other branch, or "" with no commit yet.
    var base = ""
    /// Live worktrees of the session's repository when there is more than one.
    var worktrees: [DiffWorktree] = []
    var files: [ChangedFile] = []
    /// There are more files than these.
    var truncated = false

    enum CodingKeys: String, CodingKey { case root, branch, base, worktrees, files, truncated }

    init(root: String = "", branch: String = "", base: String = "", worktrees: [DiffWorktree] = [], files: [ChangedFile] = [], truncated: Bool = false) {
        self.root = root
        self.branch = branch
        self.base = base
        self.worktrees = worktrees
        self.files = files
        self.truncated = truncated
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        root = try c.decodeIfPresent(String.self, forKey: .root) ?? ""
        branch = try c.decodeIfPresent(String.self, forKey: .branch) ?? ""
        base = try c.decodeIfPresent(String.self, forKey: .base) ?? ""
        worktrees = try c.decodeIfPresent([DiffWorktree].self, forKey: .worktrees) ?? []
        files = try c.decodeIfPresent([ChangedFile].self, forKey: .files) ?? []
        truncated = try c.decodeIfPresent(Bool.self, forKey: .truncated) ?? false
    }

    /// "fix-login since origin/main".
    var summary: String { (branch.isEmpty ? "detached" : branch) + since }

    var since: String {
        if base.isEmpty { return ", no commits yet" }
        return " since " + (base == "HEAD" ? "the last commit" : base)
    }
}

/// Asks for a session's changed files, or with a path one file's hunks
/// (ipc.DiffRequest).
nonisolated struct DiffRequest: Encodable, Equatable, Sendable {
    var host: String?
    var id: String
    var worktree: String?
    var path: String?
}

/// Asks a session's agent to explain a changed file, or some lines of its
/// diff (ipc.ExplainRequest).
nonisolated struct ExplainRequest: Encodable, Equatable, Sendable {
    var host: String?
    var id: String
    var worktree: String?
    var path: String
    var lines: [DiffLine]?
}

/// What the changes panel keeps while the app runs, and between runs: whether
/// it's open, its sizes, and whether its files show by folder.
@Observable @MainActor
final class ChangesPanelState {
    var isOpen: Bool { didSet { defaults.set(isOpen, forKey: "changes.open") } }
    /// The panel's width, and its file list's height.
    @ObservationIgnored var width: Double { didSet { defaults.set(width, forKey: "changes.width") } }
    var filesHeight: Double { didSet { defaults.set(filesHeight, forKey: "changes.filesHeight") } }
    var folders: Bool { didSet { defaults.set(folders, forKey: "changes.folders") } }
    @ObservationIgnored private let defaults: UserDefaults

    init(defaults: UserDefaults = .standard) {
        self.defaults = defaults
        isOpen = defaults.bool(forKey: "changes.open")
        width = defaults.object(forKey: "changes.width") as? Double ?? 480
        folders = defaults.bool(forKey: "changes.folders")
        filesHeight = defaults.object(forKey: "changes.filesHeight") as? Double ?? 180
    }
}

/// A row of the panel's files: a file, or in the folders view a folder.
nonisolated struct ChangesRow: Equatable, Identifiable {
    var file: ChangedFile?
    /// A folder's path, with the slash at its end; "" for a file.
    var folder = ""
    let name: String
    var depth = 0
    var closed = false
    /// Something in it isn't committed.
    var uncommitted = false

    var id: String { file?.path ?? folder }

    /// The files by folder: each folder's own folders, then its own files.
    /// Folders with nothing else in them but one folder share a row. The files
    /// are in the order of their paths, as the daemon sends them.
    static func byFolder(_ files: ArraySlice<ChangedFile>, closed: Set<String>, at: String = "", depth: Int = 0) -> [ChangesRow] {
        var out: [ChangesRow] = [], own: [ChangesRow] = []
        var i = files.startIndex
        while i < files.endIndex {
            let path = files[i].path
            let rest = path.dropFirst(at.count)
            guard let slash = rest.firstIndex(of: "/") else {
                own.append(ChangesRow(file: files[i], name: String(rest), depth: depth, uncommitted: files[i].uncommitted))
                i += 1
                continue
            }
            var folder = String(path[...slash])
            let within = files[i...].prefix { $0.path.hasPrefix(folder) }
            // What the first and the last path share, they all do.
            let shared = zip(path, within.last?.path ?? path).prefix { $0 == $1 }.map(\.0)
            if let end = shared.lastIndex(of: "/") { folder = String(shared[...end]) }
            let isClosed = closed.contains(folder)
            out.append(ChangesRow(folder: folder, name: String(folder.dropFirst(at.count).dropLast()), depth: depth, closed: isClosed,
                                  uncommitted: within.contains(where: \.uncommitted)))
            if !isClosed { out += byFolder(within, closed: closed, at: folder, depth: depth + 1) }
            i = within.endIndex
        }
        return out + own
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
    /// The files show by folder.
    private(set) var folders: Bool
    /// The folder the files' cursor is on; "" when it's on the chosen file.
    private(set) var folder = ""
    /// Another worktree of the session's repo to diff; nil for the session's own.
    private(set) var worktree: String?
    private var closed: Set<String> = []
    /// Why the last read failed, until one works.
    private(set) var problem: String?

    private let fetch: @Sendable (DiffRequest) async throws -> SessionDiff
    private let every: Duration
    /// Whether anyone can see it: it isn't read otherwise.
    private let isVisible: () -> Bool
    private var asked = 0
    private var following: Task<Void, Never>?

    init(session: Target, folders: Bool = false, every: Duration = .seconds(2),
         isVisible: @escaping () -> Bool = { true },
         fetch: @escaping @Sendable (DiffRequest) async throws -> SessionDiff) {
        self.session = session
        self.folders = folders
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

    /// The files as they show: flat, or by folder.
    var rows: [ChangesRow] {
        let files = diff?.files ?? []
        if folders { return ChangesRow.byFolder(files[...], closed: closed) }
        return files.map { ChangesRow(file: $0, name: $0.path, uncommitted: $0.uncommitted) }
    }

    /// Whether the cursor is on a row: the folder, the chosen file, or the
    /// closed folder that's in.
    func isAt(_ row: ChangesRow) -> Bool {
        if !folder.isEmpty { return row.folder == folder }
        if let file = row.file { return file.path == path }
        return row.closed && path.hasPrefix(row.folder)
    }

    func setFolders(_ on: Bool) {
        folders = on
        folder = ""
    }

    func setWorktree(_ next: String?) async {
        guard next != worktree else { return }
        worktree = next
        path = ""
        folder = ""
        file = nil
        closed = []
        await read()
    }

    func choose(_ next: String) async {
        folder = ""
        guard next != path else { return }
        path = next
        file = nil
        await read()
    }

    /// Closes or opens a folder, and puts the cursor on it. The diff that shows
    /// stays.
    func fold(_ name: String, closed isClosed: Bool) {
        folder = name
        if isClosed { closed.insert(name) } else { closed.remove(name) }
    }

    /// Moves the cursor by that many rows, and shows the file it comes to.
    func step(_ by: Int) async {
        let rows = rows
        guard !rows.isEmpty else { return }
        let at = rows.firstIndex(where: isAt) ?? 0
        await go(to: rows[min(max(at + by, 0), rows.count - 1)])
    }

    private func go(to row: ChangesRow) async {
        if let file = row.file { await choose(file.path) } else { folder = row.folder }
    }

    /// Left: closes the folder the cursor is on, or goes to the one it's in.
    func left() async {
        let rows = rows
        guard let at = rows.firstIndex(where: isAt) else { return }
        let row = rows[at]
        if row.file == nil, !row.closed {
            fold(row.folder, closed: true)
        } else if let parent = rows[..<at].last(where: { $0.depth < row.depth }) {
            await go(to: parent)
        }
    }

    /// Right: opens the folder the cursor is on, or goes into it.
    func right() async {
        guard let row = rows.first(where: isAt), row.file == nil else { return }
        if row.closed { fold(row.folder, closed: false) } else { await step(1) }
    }

    /// Reads the files, then the chosen one: the first when it's gone. What
    /// hasn't changed isn't set, so it isn't drawn again.
    func read() async {
        asked += 1
        let mine = asked
        var request = DiffRequest(host: session.host, id: session.id, worktree: worktree)
        do {
            let next = try await fetch(request)
            guard mine == asked else { return }
            if next != diff { diff = next }
            if !next.files.contains(where: { $0.path == path }) {
                path = next.files.first?.path ?? ""
                file = nil
            }
            if !folder.isEmpty, !rows.contains(where: { $0.folder == folder }) { folder = "" }
            if !path.isEmpty {
                request.path = path
                let one = try await fetch(request).files.first
                guard mine == asked else { return }
                if one != file { file = one }
            }
            if problem != nil { problem = nil }
        } catch {
            guard mine == asked else { return }
            if worktree != nil, (error as? DaemonError)?.code == "invalid" {
                worktree = nil
                await read()
                return
            }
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
        ExplainRequest(host: session.host, id: session.id, worktree: worktree, path: path, lines: lines)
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
