import Foundation
import Testing
@testable import AgentCommand

private func harness(_ id: String, _ kind: String, installed: Bool = true, fanOut: [String: [String]] = [:]) -> Harness {
    var h = Harness(id: id, kind: kind, name: id.capitalized)
    h.installed = installed
    h.fanOutSettings = fanOut
    return h
}

private let claude = harness("claude", "claude")
private let agy = harness("agy", "antigravity")

@Test func aRowStartsWithItsSavedSettingsElseAutoPermissions() {
    #expect(FanOutRow(claude).values == ["permission-mode": ["auto"]])
    #expect(FanOutRow(agy).values == ["mode": ["auto"]])
    let work = harness("work", "claude", fanOut: ["model": ["opus"], "add-dir": ["/a", "/b"]])
    var row = FanOutRow(work)
    #expect(row.values == ["model": ["opus"], "add-dir": ["/a", "/b"]] && row.settings["add-dir"] == "/a\n/b")
    row.saveAsDefault = true
    row.setHarness(agy)
    #expect(row.values == ["mode": ["auto"]] && !row.saveAsDefault, "another harness starts again")
    row.setHarness(agy)
    #expect(row.values == ["mode": ["auto"]])
}

@Test func aRowSaysItsSettingsInOneLine() {
    let order = [AgentSetting(key: "model", label: "Model", kind: "text"), AgentSetting(key: "permission-mode", label: "Permission mode", kind: "choice"),
                 AgentSetting(key: "skip-permissions", label: "Skip permissions", kind: "switch")]
    var row = FanOutRow(claude)
    row.settings = ["permission-mode": "auto", "model": "opus", "skip-permissions": "on", "other": "x"]
    #expect(row.summary(order) == "opus · auto · Skip permissions · x")
    row.settings = ["skip-permissions": "off", "model": " "]
    #expect(row.summary(order) == "no skip permissions")
}

@Test func theStartingRowsAreOneInstalledHarnessOfEachKind() {
    let gone = harness("old", "claude", installed: false)
    #expect(FanOutDraft.startingHarnesses([gone, claude, harness("work", "claude"), agy]).map(\.harnessID) == ["claude", "agy"])
    #expect(FanOutDraft.startingHarnesses([gone, harness("agy2", "antigravity", installed: false)]).isEmpty)
}

@Test func aNewFanOutGoesWhereYouAre() throws {
    let api = SessionGroup(id: "api", name: "API", order: 1, path: "/w/api")
    let plain = SessionGroup(id: "plain", name: "Plain", order: 2)
    var inner = SessionGroup(id: "inner", name: "Inner", order: 3)
    inner.parent = "api"
    var far = SessionGroup(id: "far", name: "Far", order: 4, path: "/far")
    far.host = "studio"
    var space = Workspace(id: "w1", name: "Shop")
    space.path = "/w/shop"
    let groups = [api, plain, inner, far]
    let session = try makeSession(id: "s1", cwd: "/w/s1")
    func draft(_ g: SessionGroup?, _ w: Workspace? = nil, _ s: Session? = nil) -> FanOutDraft {
        FanOutDraft(selected: g, groups: groups, workspace: w, session: s, fallback: "/home", harnesses: [claude], worktreesSetting: "")
    }
    #expect(draft(api).group == "api" && draft(api).folder == "/w/api" && draft(api).workspace == nil)
    #expect(draft(inner).group == "api" && draft(inner).folder == "/w/api", "inside a group: the one it's in")
    #expect(draft(plain, space).group == "plain" && draft(plain, space).folder == "/w/shop", "a plain group: the workspace's folder")
    #expect(draft(far, space).group == nil && draft(far, space).workspace == "w1", "a host's group isn't used")
    #expect(draft(nil, nil, session).folder == "/w/s1" && draft(nil).folder == "/home")
    #expect(draft(api).rows.map(\.harness) == [claude])
}

@Test func worktreePlacesAreTheSettingsValues() {
    for (setting, place, folder) in [("", WorktreePlace.state, ""), ("beside", .beside, ""), ("inside", .inside, ""), ("~/wt", .folder, "~/wt")] {
        let got = WorktreePlace.of(setting: setting)
        #expect(got.place == place && got.folder == folder)
        #expect(place.setting(folder: folder) == setting)
    }
    #expect(WorktreePlace.state.request(folder: "", stateDir: "/s") == "/s/worktrees", "named in full, whatever the setting says")
    #expect(WorktreePlace.inside.request(folder: "", stateDir: "/s") == "inside")
    #expect(WorktreePlace.folder.example(folder: "~/wt", repo: "shop") == "~/wt/shop/<session>")
    #expect(WorktreePlace.beside.example(folder: "", repo: "shop").hasPrefix("shop.worktrees/<session>"))
}

@Test func aFanOutDraftSaysWhatsMissing() {
    var d = FanOutDraft(folder: "/w", harnesses: [claude], worktreesSetting: "~/wt")
    #expect(d.place == .folder && d.placeFolder == "~/wt")
    #expect(d.problem(inRepo: true) == "Write the prompt.")
    d.prompt = "# Fix the login bug\n\nmore"
    #expect(d.problem(inRepo: true) == nil && d.defaultName == "Fix the login bug")
    d.placeFolder = " "
    #expect(d.problem(inRepo: true) == "Choose the folder the worktrees go in." && d.problem(inRepo: false) == nil)
    d.folder = ""
    #expect(d.problem(inRepo: false) == "Choose the folder its sessions start from.")
    d.rows[0].settings["model"] = "opus"
    #expect(d.firstSessionName == "Fix the login bug - Claude (opus)")
    d.name = " Login "
    #expect(d.firstSessionName == "Login - Claude (opus)")
    d.name = ""
    d.rows = []
    #expect(d.problem(inRepo: false) == "Add a harness to run the prompt in." && d.firstSessionName == "Fix the login bug")
    d.prompt = "Rewrite the whole checkout flow so that it takes one page instead of three"
    #expect(d.defaultName == "Rewrite the whole checkout flow so that…")
    d.prompt = ""
    #expect(d.defaultName == "Fan-out")
}

@Test func aNewFanOutAsksForWhatTheFormSays() throws {
    var d = FanOutDraft(folder: "/w/shop", group: "api", workspace: "w1", harnesses: [claude, agy], worktreesSetting: "beside")
    d.prompt = "go"
    d.rows[0].settings = ["model": "opus", "permission-mode": "auto"]
    let r = d.newRequest(inRepo: true, stateDir: "/s")
    #expect(r.prompt == "go" && r.dir == "/w/shop" && r.worktree && r.worktree_folder == "beside" && r.name == nil)
    #expect(r.group_id == "api" && r.workspace_id == nil, "in a group: its workspace")
    #expect(r.runs == [FanOutRequest.Run(harness_id: "claude", settings: ["model": ["opus"], "permission-mode": ["auto"]]),
                       FanOutRequest.Run(harness_id: "agy", settings: ["mode": ["auto"]])])
    let json = try #require(String(data: JSONEncoder().encode(r), encoding: .utf8))
    #expect(json.contains(#""worktree_folder":"beside""#) && json.contains(#""group_id":"api""#))
    // Outside a repo, or switched off: no worktrees, and nowhere for them.
    let outside = d.newRequest(inRepo: false, stateDir: "/s")
    #expect(!outside.worktree && outside.worktree_folder == nil)
    d.group = nil
    d.name = " Login "
    #expect(d.newRequest(inRepo: true, stateDir: "/s").workspace_id == "w1" && d.newRequest(inRepo: true, stateDir: "/s").name == "Login")
    // A kind with no id goes as the kind.
    d.rows = [FanOutRow(Harness.claude)]
    #expect(d.runs == [FanOutRequest.Run(harness_kind: "claude", settings: ["permission-mode": ["auto"]])])
}

@Test func saveAsDefaultSavesEachHarnessOnce() {
    var d = FanOutDraft(folder: "/w", harnesses: [claude, claude, agy])
    d.rows[0].saveAsDefault = true
    d.rows[1].saveAsDefault = true
    d.rows[1].settings = ["model": "opus"]
    #expect(d.defaultSaves == [HarnessList.Save(id: "claude", fanout_settings: ["model": ["opus"]])], "the last row of a harness wins")
    #expect(d.placeSetting(inRepo: true) == nil)
    d.savePlace = true
    d.place = .inside
    #expect(d.placeSetting(inRepo: true) == "inside" && d.placeSetting(inRepo: false) == nil)
    d.worktree = false
    #expect(d.placeSetting(inRepo: true) == nil)
}

@Test func fanningOutAgainRunsTheFanOutsPrompt() throws {
    let group = try JSONDecoder().decode(SessionGroup.self, from: Data(#"""
        {"id":"fo","name":"fix login","kind":"fanout","fanout":{"prompt":"Fix it","dir":"/w/api","worktree":true,"worktree_folder":"inside","runs":[]}}
        """#.utf8))
    #expect(group.fanOut?.worktreeFolder == "inside")
    let d = FanOutDraft(adding: group, harnesses: [agy, claude])
    #expect(!d.isNew && d.prompt == "Fix it" && d.folder == "/w/api" && d.worktree && d.rows.map(\.harness) == [agy])
    #expect(d.problem(inRepo: false) == nil, "the fan-out has its prompt and folder")
    #expect(d.addRequest == FanOutAddRequest(group_id: "fo", runs: [FanOutRequest.Run(harness_id: "agy", settings: ["mode": ["auto"]])]))
    #expect(FanOutDraft().addRequest == nil)
}

@Test func aFolderInARepoIsFound() throws {
    let root = FileManager.default.temporaryDirectory.appendingPathComponent("fanout-\(UUID().uuidString)")
    let deep = root.appendingPathComponent("app/src")
    try FileManager.default.createDirectory(at: deep, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: root) }
    #expect(!FanOutDraft.inGitRepo(deep.path) && !FanOutDraft.inGitRepo(""))
    try FileManager.default.createDirectory(at: root.appendingPathComponent(".git"), withIntermediateDirectories: true)
    #expect(FanOutDraft.inGitRepo(deep.path) && FanOutDraft.inGitRepo(root.path))
    #expect(FanOutDraft.repoRoot(deep.path).map { URL(fileURLWithPath: $0).lastPathComponent } == root.lastPathComponent)
}

@Test func movingOutOfAFanOutIsAskedAbout() throws {
    let fan = try JSONDecoder().decode(SessionGroup.self, from: Data(#"{"id":"fo","name":"fix login","kind":"fanout","fanout":{"prompt":"x","dir":"/w"}}"#.utf8))
    let groups = [SessionGroup(id: "api", name: "API", order: 1), fan]
    var a = try makeSession(id: "a", name: "fix login - Claude")
    a.groupID = "fo"
    var b = try makeSession(id: "b", name: "fix login - Antigravity")
    b.groupID = "fo"
    var c = try makeSession(id: "c", name: "other")
    c.groupID = "api"
    let leaving = SidebarLayout.leavingFanOuts([a, c, b], to: SessionGroup.key("", "api"), groups: groups)
    #expect(leaving.count == 1 && leaving[0].fanOut.id == "fo" && leaving[0].sessions.map(\.id) == ["a", "b"])
    #expect(SidebarLayout.leavingFanOuts([a], to: fan.key, groups: groups).isEmpty, "staying in it")
    #expect(SidebarLayout.leavingFanOuts([a], to: nil, groups: groups).count == 1, "to no group")
    let one = Palette.leaveFanOutPrompt([a], fan)
    #expect(one.title == "Move fix login - Claude out of the fan-out fix login?" && one.note.hasPrefix("It leaves the fan-out for good"))
    #expect(Palette.leaveFanOutPrompt([a, b], fan).title == "Move 2 sessions out of the fan-out fix login?")
}
