import Foundation
import Testing

@testable import AgentCommand

/// The daemon's answers as Go writes them (internal/ipc/testdata/wire): a field
/// renamed on either side fails here and in Go's tests.
private func fixture(_ name: String) throws -> Data {
    let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
        .deletingLastPathComponent().deletingLastPathComponent()
    return try Data(contentsOf: root.appendingPathComponent("internal/ipc/testdata/wire/\(name)"))
}

@Test func aFanOutsAnswerDecodesAsTheDaemonWritesIt() throws {
    let answer = try JSONDecoder().decode(FanOutResult.self, from: fixture("fanout.json"))
    #expect(answer.group?.isFanOut == true && answer.group?.name == "fix login" && answer.sessions.map(\.id) == ["s1"])
    #expect(answer.failed == [FanOutResult.Failure(harness: "Antigravity", error: "Antigravity isn't installed on this host")])
    #expect(answer.failureText == "Antigravity didn't start: Antigravity isn't installed on this host")
}

@Test func theSnapshotDecodesAsTheDaemonWritesIt() throws {
    let snap = try JSONDecoder().decode(Snapshot.self, from: fixture("snapshot.json"))
    let sessions = try #require(snap.sessions)
    #expect(sessions.map(\.id) == ["s1", "s2", "s3", "s4", "s5"] && sessions.allSatisfy { $0.id.hasPrefix("s") })
    // s5 is in a folder, a type the app doesn't know: it shows in the folder's
    // group (design 7.2).
    #expect(snap.others?.first?.type == "folder" && (sessions[4].groupID ?? "").isEmpty)
    #expect(snap.sessionsInGroups().first { $0.id == "s5" }?.groupID == "g1")
    let api = sessions[0]
    #expect(api.name == "api" && api.cwd == "/w/api" && api.status == "waiting" && api.statusDetail == "Allow Bash?")
    #expect(api.unseen && api.isRemote && api.claudeSessionID == "c-1" && api.groupID == "g1" && api.description == "fix the login bug")
    #expect(api.attention?.reason == "waiting" && api.runningAgent == .claude && api.can(.attach) && api.displayName == "api")
    #expect(api.lastEventAt == "2026-11-20T09:01:00Z")
    let docs = sessions[1]
    #expect(docs.parent == "set1" && docs.order == 2 && !docs.unseen && docs.statusDetail == nil, "left out: not set")
    #expect(docs.worktree == "/state/worktrees/docs/docs" && api.worktree.isEmpty && docs.folderHelp.contains("A worktree acmd made"))
    #expect(api.folderHelp == "/w/api")
    #expect(docs.parentSession == "s1" && api.parentSession.isEmpty, "docs was started from api")
    let build = sessions[3]
    #expect(build.isOnHost && build.hostName == "studio" && build.remoteID == "r9" && build.jobID == "j1")
    #expect(snap.sets?.first?.id == "set1" && snap.sets?.first?.parent == "g1")
    // acmd's Tailscale node, and a host reached over the tailnet.
    #expect(snap.tailscale?.isRunning == true && snap.tailscale?.login == "you@example.com" && snap.tailscale?.name == "acmd-mac")
    #expect(snap.remoteHosts?.map(\.tailnet) == [false, true])
    // Harnesses, and each session's.
    let harnesses = try #require(snap.harnesses)
    #expect(harnesses.map(\.name) == ["Claude", "Work", "Antigravity"] && harnesses[1].configDir == "~/.claude-work" && !harnesses[2].installed)
    #expect(harnesses[1].fanOutSettings == ["model": ["opus"], "permission-mode": ["auto"]] && harnesses[0].fanOutSettings.isEmpty)
    #expect(api.harnessID == "h-work" && api.harnessKind == "claude" && sessions[2].harnessKind == "terminal")

    // The web UI.
    let web = try #require(snap.web)
    #expect(web == WebState(enabled: true, listening: true, port: 7434, url: "http://localhost:7434"))
    #expect(web.line == "On, at http://localhost:7434" && web.page?.port == 7434)

    let groups = try #require(snap.groups)
    #expect(groups[0] == SessionGroup(id: "g1", name: "Backend", color: "blue", order: 10, workspaceID: "local"))
    #expect(groups[1].workspaceID == "w2" && groups[1].workspaceKey == Workspace.key("", "w2"))
    // Workspaces: this Mac's default, one with a path and links, an archived
    // one and a host's default.
    let spaces = try #require(snap.workspaces)
    #expect(spaces.map(\.title) == ["mac (local)", "Clients", "Old", "studio (remote)"])
    #expect(spaces[0].isDefault && !spaces[1].isDefault && spaces[1].path == "/w/clients" && spaces[1].description == "Client work")
    #expect(spaces[1].links.map(\.title) == ["Docs", "https://github.com/example/repo"] && spaces[2].isArchived && spaces[3].host == "studio")
    #expect(sessions[2].workspaceID == "w2" && sessions[0].workspaceKey == spaces[0].key)
    #expect(groups[1].name == "Docs" && groups[1].order == 20 && !groups[1].isArchived && !groups[1].isSchedule)
    #expect(groups[1].isFolder && groups[1].worktreeSetup == "make deps" && groups[0].worktreeSetup.isEmpty)
    #expect(spaces[1].worktreeSetup == "npm ci" && spaces[0].worktreeSetup.isEmpty)
    #expect(groups[2].isSchedule && groups[2].jobID == "j1" && groups[2].parent == "g1", "job j1's schedule group")
    // A fan-out inside g1: its prompt, folder and each session's harness and settings.
    let fan = try #require(groups[3].fanOut)
    #expect(groups[3].isFanOut && groups[3].parent == "g1" && !groups[2].isFanOut && fan.prompt == "Fix the login bug" && fan.worktree)
    #expect(fan.runs.map(\.sessionID) == ["s6", "s7"] && fan.runs[0].settings["model"] == ["opus"] && fan.runs[1].harnessKind == "antigravity")
    // Sessions in no group have no group or parent on the wire.
    #expect(sessions[2].groupID == nil && sessions[2].groupKey == nil && sessions[2].parent == nil)

    #expect(snap.inbox?.first?.options == ["Yes", "No"] && snap.inbox?.first?.sessionID == "s1")
    let job = try #require(snap.jobs?.first)
    #expect(job.name == "nightly" && job.form?.kind == "daily" && job.form?.hour == 2 && job.autoArchive && job.groupID == "g1")
    #expect(snap.settings?["speech.enabled"] == .bool(true))
    #expect(snap.health?.first?.id == "hooks" && snap.features?.host.os == "darwin" && snap.features?.host.sessions == true && snap.speech?.voice == "af_bella")
}

@Test func answersDecodeAsTheDaemonWritesThem() throws {
    // A session's history: your pick on a permission, and your prompt before it.
    let page = try JSONDecoder().decode(Page<InboxItem>.self, from: fixture("inbox.json"))
    #expect(page.nextCursor == "b2" && page.items.map(\.itemID) == [3, 2])
    #expect(page.items[0].answer == "Yes" && !page.items[0].isPrompt)
    #expect(page.items[1].isPrompt && page.items[1].text == "run the tests\nthen lint" && page.items[1].answer == "")
    // A transcript's page: one of each kind of entry.
    let transcript = try JSONDecoder().decode(TranscriptPage.self, from: fixture("transcript.json"))
    #expect(transcript.conversation == "conv-1" && transcript.nextCursor == "bzE" && transcript.end == 7)
    #expect(transcript.entries.map(\.kind) == ["prompt", "reply", "tool", "result", "note", "reply"])
    let tool = transcript.entries[2], result = transcript.entries[3]
    #expect(tool.tool == "Bash" && tool.toolID == "toolu_1" && tool.summary == "go test ./internal/remote" && tool.input.contains("command"))
    #expect(result.toolID == "toolu_1" && result.error && result.cut && transcript.entries[5].text == "Fixed.")
    // Each entry's time, if the agent gave one: the last has none.
    #expect(transcript.entries[0].time == Timestamps.date("2026-11-20T09:00:00Z") && transcript.entries[5].time == nil)
    let s = try JSONDecoder().decode(Session.self, from: fixture("session.json"))
    #expect(s.id == "s1" && s.status == "waiting")
    // Its sub-agents: one done, with all it says, and one running, with none.
    #expect(s.subagents == [Subagent(id: "a1f", description: "Look at the auth code", type: "Explore", status: "done", toolID: "toolu_1"),
                            Subagent(id: "b2e", status: "running")])
    #expect(transcript.subagents == s.subagents && s.subagents[1].title == "Sub-agent b2e" && s.subagents[1].isRunning)
    let results = try JSONDecoder().decode(BatchResults.self, from: fixture("results.json"))
    #expect(results.results.map(\.ok) == [true, false, false] && results.results[1].code == "host_unreachable")
    #expect(results.note == "Kept its worktree /w/wt: it has changes that aren't committed." && BatchResults().note == nil)
    let error = try JSONSerialization.jsonObject(with: fixture("error.json")) as? [String: Any]
    #expect(error?["ok"] as? Bool == false && error?["code"] as? String == "not_supported")
    // The daemon's hello: the version agreed, its range and its ops.
    let hello = try JSONDecoder().decode(DaemonHello.self, from: fixture("hello.json"))
    #expect(hello.proto == 2 && hello.protoMin == 2 && hello.protoMax == 3 && hello.ops.contains("snapshot"))
    #expect((DaemonConnection.protoMin...DaemonConnection.proto).contains(hello.proto), "the app speaks the version agreed")
    let old = try JSONDecoder().decode(DaemonHello.self, from: Data(#"{"proto": 1, "version": "0.70.0"}"#.utf8))
    #expect(old.protoMin == 1 && old.protoMax == 1 && old.ops.isEmpty, "a daemon from before ranges speaks its one version")
}

/// A session in a container of a type the app doesn't know goes in its
/// nearest group, on its own host; with none, in its host's Default.
@Test func sessionsInUnknownContainersFindTheirGroup() throws {
    let json = #"""
    {"sessions": [
      {"id": "a", "name": "a", "parent": "f2", "kind": "hosted", "status": "done"},
      {"id": "b", "name": "b", "parent": "w1", "kind": "hosted", "status": "done"},
      {"id": "c", "name": "c", "parent": "f1", "host": "studio", "kind": "hosted", "status": "done"},
      {"id": "d", "name": "d", "parent": "loop", "kind": "hosted", "status": "done"},
      {"id": "e", "name": "e", "group_id": "g1", "parent": "f2", "kind": "hosted", "status": "done"}],
     "groups": [{"id": "g1", "name": "One"}, {"id": "g1", "name": "Theirs", "host": "studio"}],
     "others": [{"type": "folder", "id": "f1", "parent": "g1"}, {"type": "folder", "id": "f2", "parent": "f1"},
                {"type": "workspace", "id": "w1"}, {"type": "folder", "id": "f1", "host": "studio", "parent": "g1"},
                {"type": "folder", "id": "loop", "parent": "loop"}]}
    """#
    let snap = try JSONDecoder().decode(Snapshot.self, from: Data(json.utf8))
    let placed = Dictionary(uniqueKeysWithValues: snap.sessionsInGroups().map { ($0.id, $0.groupID) })
    #expect(placed["a"] == "g1", "two folders up")
    #expect(placed["b"] == .some(nil), "a container with no group above it: its host's Default")
    #expect(placed["c"] == "g1", "on its own host")
    #expect(placed["d"] == .some(nil), "a loop ends")
    #expect(placed["e"] == "g1", "a group it names stands")
}

@Test func aSessionsChangesDecodeAsTheDaemonWritesThem() throws {
    let list = try JSONDecoder().decode(SessionDiff.self, from: fixture("diff.json"))
    #expect(list.summary == "fix-auth since origin/main" && list.root == "/w/api" && list.truncated)
    #expect(list.worktrees == [
        DiffWorktree(path: "/w/api", branch: "fix-auth", current: true),
        DiffWorktree(path: "/w/api-wt", branch: "feat-ui"),
    ])
    #expect(list.files == [
        ChangedFile(path: "auth/token.go", uncommitted: true, added: 2, removed: 1),
        ChangedFile(path: "docs/new name.md", oldPath: "docs/old.md", status: "renamed"),
        ChangedFile(path: "logo.png", status: "added", untracked: true, uncommitted: true, binary: true),
        ChangedFile(path: "undone.go", status: "reverted", uncommitted: true),
    ])
    let one = try #require(try JSONDecoder().decode(SessionDiff.self, from: fixture("diff_file.json")).files.first)
    #expect(one.truncated && one.hunks.first?.header == "@@ -4,2 +4,3 @@ func check() {")
    #expect(one.hunks.first?.lines[1] == DiffLine(kind: "delete", old: 5, text: "\treturn t != nil"))
    #expect(one.hunks.first?.lines.map { $0.uncommitted == true } == [false, false, false, true, false])
    #expect(one.hunks.first?.lines.last == DiffLine(kind: "note", text: "No newline at end of file"))
}
