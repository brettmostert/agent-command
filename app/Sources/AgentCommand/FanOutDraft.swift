import Foundation

/// Where a fan-out's worktrees go: the choices the New Fan-out form offers,
/// as the worktrees.folder setting says them.
nonisolated enum WorktreePlace: String, CaseIterable, Identifiable {
    case state, beside, inside, folder
    var id: String { rawValue }

    var label: String {
        switch self {
        case .state: "acmd's state folder"
        case .beside: "Beside the repo"
        case .inside: "Inside the repo"
        case .folder: "A folder of your own"
        }
    }

    /// Where that puts a session's worktree of the repo named repo.
    func example(folder: String, repo: String) -> String {
        switch self {
        case .state: "~/.local/state/agent-command/worktrees/\(repo)/<session>"
        case .beside: "\(repo).worktrees/<session>, next to the repo"
        case .inside: "\(repo)/.worktrees/<session>, which git is told to ignore"
        case .folder: (folder.isEmpty ? "the folder" : folder) + "/\(repo)/<session>"
        }
    }

    /// The place a worktrees.folder setting names, with its folder.
    static func of(setting: String) -> (place: WorktreePlace, folder: String) {
        switch setting.trimmingCharacters(in: .whitespaces) {
        case "": (.state, "")
        case "beside": (.beside, "")
        case "inside": (.inside, "")
        case let path: (.folder, path)
        }
    }

    /// The worktrees.folder setting for it.
    func setting(folder: String) -> String {
        switch self {
        case .state: ""
        case .beside: "beside"
        case .inside: "inside"
        case .folder: folder.trimmingCharacters(in: .whitespaces)
        }
    }

    /// What a fan-out asks for: the setting, except that the state folder is
    /// named in full, so it holds whatever worktrees.folder says.
    func request(folder: String, stateDir: String) -> String {
        self == .state ? stateDir + "/worktrees" : setting(folder: folder)
    }
}

/// One harness the New Fan-out form runs the prompt in, with its settings as
/// the form edits them (one text each, a list's values one a line).
nonisolated struct FanOutRow: Identifiable, Equatable {
    let id: UUID
    var harness: Harness
    var settings: [String: String]
    /// Saves these settings as the harness's default for fan-outs.
    var saveAsDefault = false

    init(_ harness: Harness, id: UUID = UUID()) {
        self.id = id
        self.harness = harness
        settings = SettingValues.text(Self.starting(harness))
    }

    /// What a row of harness starts with: its saved default for fan-outs, or
    /// its kind's permission mode set to auto.
    static func starting(_ harness: Harness) -> [String: [String]] {
        if !harness.fanOutSettings.isEmpty { return harness.fanOutSettings }
        switch harness.kind {
        case "claude": return ["permission-mode": ["auto"]]
        case "antigravity": return ["mode": ["auto"]]
        default: return [:]
        }
    }

    /// Another harness: its own starting settings, as the job form clears them.
    mutating func setHarness(_ harness: Harness) {
        guard harness != self.harness else { return }
        self.harness = harness
        settings = SettingValues.text(Self.starting(harness))
        saveAsDefault = false
    }

    var values: [String: [String]] { SettingValues.values(settings) }

    /// Its settings in a line, in the order the harness lists them:
    /// "opus · auto". Empty for none.
    func summary(_ order: [AgentSetting]) -> String {
        let values = values
        let known = order.filter { values[$0.key] != nil }.map { setting in
            setting.isSwitch ? (values[setting.key] == ["on"] ? setting.label : "no " + setting.label.lowercased())
                : values[setting.key, default: []].joined(separator: ", ")
        }
        let others = values.keys.sorted().filter { key in !order.contains { $0.key == key } }
        return (known + others.map { values[$0, default: []].joined(separator: ", ") }).joined(separator: " · ")
    }
}

/// What the New Fan-out form edits: a new fan-out, or more harnesses for one
/// (Fan Out to Another Harness…).
nonisolated struct FanOutDraft: Equatable {
    /// A new fan-out, or more runs of fan-out groupID's prompt.
    enum Mode: Equatable {
        case new
        case add(groupID: String, name: String, prompt: String)
    }

    var mode = Mode.new
    var name = ""
    var prompt = ""
    var folder = ""
    /// The top-level group or folder it goes in (an id), else the top of
    /// workspace (an id; nil for the default).
    var group: String?
    var workspace: String?
    var rows: [FanOutRow] = []
    var worktree = true
    var place = WorktreePlace.state
    var placeFolder = ""
    /// Saves place as the worktrees.folder setting.
    var savePlace = false

    var isNew: Bool { mode == .new }

    /// A new fan-out from folder, in group or workspace, with a row for each
    /// harness, and the worktrees where worktrees.folder puts them.
    init(folder: String = "", group: String? = nil, workspace: String? = nil, harnesses: [Harness] = [], worktreesSetting: String = "") {
        (self.folder, self.group, self.workspace) = (folder, group, workspace)
        rows = harnesses.map { FanOutRow($0) }
        (place, placeFolder) = WorktreePlace.of(setting: worktreesSetting)
    }

    /// A new fan-out for what's selected on this Mac: in the selected top-level
    /// group or folder, or the one the selected group is inside; from its
    /// folder, else the workspace's, else the selected session's, else
    /// fallback. A host's group or session isn't used: it goes on this Mac.
    init(selected group: SessionGroup?, groups: [SessionGroup], workspace: Workspace?, session: Session?, fallback: String,
         harnesses: [Harness], worktreesSetting: String) {
        var top = group.flatMap { $0.host.isEmpty ? $0 : nil }
        if let g = top, !g.parent.isEmpty { top = groups.first { $0.host.isEmpty && $0.id == g.parent } }
        if let g = top, !g.holdsGroups { top = nil }
        let space = workspace.flatMap { $0.host.isEmpty ? $0 : nil }
        let mine = session.flatMap { $0.isOnHost ? nil : $0 }
        let folder = [top?.path, space?.path, mine?.cwd].compactMap { $0?.nilIfEmpty }.first ?? fallback
        self.init(folder: folder, group: top?.id, workspace: top == nil ? space?.id : nil, harnesses: harnesses, worktreesSetting: worktreesSetting)
    }

    /// The rows a new fan-out starts with: the first installed harness of each
    /// kind. A kind with none installed has no row.
    static func startingHarnesses(_ all: [Harness]) -> [Harness] {
        Harness.known.map(\.kind).compactMap { kind in all.first { $0.kind == kind && $0.installed } }
    }

    /// More harnesses for fan-out group: one row, the first harness.
    init(adding group: SessionGroup, harnesses: [Harness]) {
        mode = .add(groupID: group.id, name: group.name, prompt: group.fanOut?.prompt ?? "")
        name = group.name
        prompt = group.fanOut?.prompt ?? ""
        folder = group.fanOut?.dir ?? ""
        worktree = group.fanOut?.worktree ?? false
        rows = harnesses.prefix(1).map { FanOutRow($0) }
    }

    /// The name the daemon gives it when none is typed: the prompt's first
    /// line, without Markdown's marks, at most 40 characters (Go fanOutName).
    /// The name the first row's session gets, as the daemon names it: the
    /// fan-out's, its harness's and its model, "Fix it - Claude (opus)".
    var firstSessionName: String {
        let fanOut = name.trimmingCharacters(in: .whitespaces).isEmpty ? defaultName : name.trimmingCharacters(in: .whitespaces)
        guard let row = rows.first else { return fanOut }
        let model = row.values["model"]?.first ?? ""
        return fanOut + " - " + row.harness.name + (model.isEmpty ? "" : " (\(model))")
    }

    var defaultName: String {
        let first = prompt.trimmingCharacters(in: .whitespacesAndNewlines).split(separator: "\n", maxSplits: 1).first.map(String.init) ?? ""
        var line = first.trimmingCharacters(in: .whitespaces)
        while let c = line.first, "#>*- ".contains(c) { line.removeFirst() }
        line = line.trimmingCharacters(in: .whitespaces)
        if line.count > 40 {
            var cut = String(line.prefix(40))
            if let space = cut.lastIndex(of: " "), cut.distance(from: cut.startIndex, to: space) > 20 { cut = String(cut[..<space]) }
            line = cut.trimmingCharacters(in: .whitespaces) + "…"
        }
        return line.isEmpty ? "Fan-out" : line
    }

    /// What stops it starting, or nil. inRepo says whether the folder is in a
    /// git repo.
    func problem(inRepo: Bool) -> String? {
        if rows.isEmpty { return "Add a harness to run the prompt in." }
        guard isNew else { return nil }
        if prompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { return "Write the prompt." }
        if folder.trimmingCharacters(in: .whitespaces).isEmpty { return "Choose the folder its sessions start from." }
        if worktree && inRepo && place == .folder && placeFolder.trimmingCharacters(in: .whitespaces).isEmpty {
            return "Choose the folder the worktrees go in."
        }
        return nil
    }

    /// Whether its sessions get worktrees: asked for, and the folder is in a repo.
    func worktrees(inRepo: Bool) -> Bool { worktree && inRepo }

    /// The harnesses whose rows save their settings as their default for
    /// fan-outs: the last such row of each.
    var defaultSaves: [HarnessList.Save] {
        var saves: [String: HarnessList.Save] = [:]
        var order: [String] = []
        for row in rows where row.saveAsDefault && !row.harness.harnessID.isEmpty {
            if saves[row.harness.harnessID] == nil { order.append(row.harness.harnessID) }
            saves[row.harness.harnessID] = HarnessList.Save(id: row.harness.harnessID, fanout_settings: row.values)
        }
        return order.compactMap { saves[$0] }
    }

    /// The worktrees.folder setting to save, when Save as Default is on.
    func placeSetting(inRepo: Bool) -> String? {
        savePlace && worktrees(inRepo: inRepo) ? place.setting(folder: placeFolder) : nil
    }

    var runs: [FanOutRequest.Run] {
        rows.map { FanOutRequest.Run(harness_id: $0.harness.harnessID.nilIfEmpty, harness_kind: $0.harness.harnessID.isEmpty ? $0.harness.kind : nil,
                                     settings: $0.values.isEmpty ? nil : $0.values) }
    }

    /// fanout.new's request (internal/ipc.FanOutNewRequest).
    func newRequest(inRepo: Bool, stateDir: String) -> FanOutRequest {
        let wt = worktrees(inRepo: inRepo)
        return FanOutRequest(name: name.trimmingCharacters(in: .whitespaces).nilIfEmpty, prompt: prompt,
                             dir: folder.trimmingCharacters(in: .whitespaces), worktree: wt,
                             worktree_folder: wt ? place.request(folder: placeFolder, stateDir: stateDir) : nil,
                             group_id: group?.nilIfEmpty, workspace_id: group?.nilIfEmpty == nil ? workspace?.nilIfEmpty : nil, runs: runs)
    }

    /// fanout.add's request (internal/ipc.FanOutAddRequest), for a draft adding to one.
    var addRequest: FanOutAddRequest? {
        guard case .add(let id, _, _) = mode else { return nil }
        return FanOutAddRequest(group_id: id, runs: runs)
    }

    /// Whether path is inside a git repo: a .git there or in a folder above.
    static func inGitRepo(_ path: String) -> Bool { repoRoot(path) != nil }

    /// The folder of the git repo path is in: where there's a .git, there or
    /// above. nil outside one.
    static func repoRoot(_ path: String) -> String? {
        guard !path.trimmingCharacters(in: .whitespaces).isEmpty else { return nil }
        var dir = URL(fileURLWithPath: NSString(string: path).expandingTildeInPath).standardizedFileURL
        while true {
            if FileManager.default.fileExists(atPath: dir.appendingPathComponent(".git").path) { return dir.path }
            let up = dir.deletingLastPathComponent()
            if up.path == dir.path { return nil }
            dir = up
        }
    }
}

/// fanout.new's request (internal/ipc.FanOutNewRequest).
nonisolated struct FanOutRequest: Encodable, Equatable, Sendable {
    nonisolated struct Run: Encodable, Equatable, Sendable {
        var harness_id: String?
        var harness_kind: String?
        var settings: [String: [String]]?
    }

    var name: String?
    var prompt: String
    var dir: String
    var worktree: Bool
    var worktree_folder: String?
    var group_id: String?
    var workspace_id: String?
    var runs: [Run]
}

/// fanout.add's request (internal/ipc.FanOutAddRequest).
nonisolated struct FanOutAddRequest: Encodable, Equatable, Sendable {
    var group_id: String
    var runs: [FanOutRequest.Run]
}

/// What fanout.new and fanout.add answer: the fan-out, the sessions they
/// started, and the runs that didn't start, with why.
nonisolated struct FanOutResult: Decodable, Sendable {
    nonisolated struct Failure: Decodable, Equatable, Sendable {
        var harness: String
        var error: String
    }

    var group: SessionGroup?
    var sessions: [Session]
    var failed: [Failure]

    enum CodingKeys: String, CodingKey { case group, sessions, failed }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        group = try c.decodeIfPresent(SessionGroup.self, forKey: .group)
        sessions = try c.decodeIfPresent([Session].self, forKey: .sessions) ?? []
        failed = try c.decodeIfPresent([Failure].self, forKey: .failed) ?? []
    }

    /// The runs that didn't start, said in a sentence, or nil.
    var failureText: String? {
        failed.isEmpty ? nil : failed.map { "\($0.harness) didn't start: \($0.error)" }.joined(separator: "; ")
    }
}
