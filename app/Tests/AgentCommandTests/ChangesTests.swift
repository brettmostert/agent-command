import AppKit
import Foundation
import Testing

@testable import AgentCommand

/// A repo as a test serves it: its files change as the test goes.
private nonisolated final class FakeRepo: @unchecked Sendable {
    private let lock = NSLock()
    private var _files: [ChangedFile]
    private var _asked: [DiffRequest] = []
    private var _failure: DaemonError?

    init(_ files: [ChangedFile]) { _files = files }

    var files: [ChangedFile] {
        get { lock.withLock { _files } }
        set { lock.withLock { _files = newValue } }
    }
    var failure: DaemonError? {
        get { lock.withLock { _failure } }
        set { lock.withLock { _failure = newValue } }
    }
    var asked: [DiffRequest] { lock.withLock { _asked } }

    func fetch(_ r: DiffRequest) throws -> SessionDiff {
        try lock.withLock {
            _asked.append(r)
            if let _failure { throw _failure }
            let files = r.path.map { path in _files.filter { $0.path == path } } ?? _files.map {
                var f = $0
                f.hunks = []
                return f
            }
            return SessionDiff(root: "/w", branch: "fix", base: "main", files: files)
        }
    }
}

private func file(_ path: String, _ lines: String...) -> ChangedFile {
    ChangedFile(path: path, added: lines.count, hunks: [DiffHunk(header: "@@ -1 +1 @@", lines: lines.enumerated().map {
        DiffLine(kind: "add", new: $0.offset + 1, text: $0.element)
    })])
}

@MainActor
private func model(_ repo: FakeRepo, host: String = "", every: Duration = .seconds(60), isVisible: @escaping () -> Bool = { true }) -> ChangesModel {
    ChangesModel(session: Target(host: host, id: "s1"), every: every, isVisible: isVisible) { try repo.fetch($0) }
}

@Suite @MainActor
struct ChangesModelTests {
    @Test func itOpensOnTheFirstFileAndKeepsYourPlace() async {
        let repo = FakeRepo([file("a", "1"), file("b", "2")])
        let m = model(repo, host: "studio")
        await m.read()
        #expect(m.path == "a" && m.file?.hunks.first?.lines.first?.text == "1" && m.diff?.files.count == 2)
        #expect(repo.asked == [DiffRequest(host: "studio", id: "s1"),
                               DiffRequest(host: "studio", id: "s1", path: "a")])
        await m.choose("b")
        repo.files = [file("a0", "0"), file("b", "3")]
        await m.read()
        #expect(m.path == "b" && m.file?.hunks.first?.lines.first?.text == "3")
        repo.files = [file("a0", "0")]
        await m.read()
        #expect(m.path == "a0" && m.file?.path == "a0")
        repo.files = []
        await m.read()
        #expect(m.path.isEmpty && m.file == nil && m.diff?.files.isEmpty == true)
        await m.step(1)
        #expect(m.path.isEmpty)
    }

    @Test func itStepsThroughTheFilesAndStopsAtTheEnds() async {
        let m = model(FakeRepo([file("a"), file("b"), file("c")]))
        await m.read()
        var seen: [String] = []
        for by in [1, 1, 1, -1, -5] {
            await m.step(by)
            seen.append(m.path)
        }
        #expect(seen == ["b", "c", "c", "b", "a"])
    }

    @Test func itSaysWhatItComparesWithAndAsksAboutAChange() async {
        let m = model(FakeRepo([file("a", "1")]))
        await m.read()
        #expect(m.diff?.summary == "fix since main")
        #expect(SessionDiff(branch: "fix", base: "HEAD").summary == "fix since the last commit")
        #expect(SessionDiff().summary == "detached, no commits yet")
        let line = DiffLine(kind: "add", new: 1, text: "1", uncommitted: true)
        #expect(m.explaining("a", [line]) == ExplainRequest(host: nil, id: "s1", path: "a", lines: [line]))
    }

    @Test func itSwitchesWorktreesAndFallsBackWhenGone() async {
        let repo = FakeRepo([file("a", "1")])
        let m = model(repo)
        await m.read()
        await m.setWorktree("/w-other")
        #expect(m.worktree == "/w-other")
        #expect(repo.asked.last == DiffRequest(host: nil, id: "s1", worktree: "/w-other", path: "a"))
        #expect(m.explaining("a") == ExplainRequest(host: nil, id: "s1", worktree: "/w-other", path: "a", lines: nil))

        // Invalid worktree falls back cleanly to the session's own worktree.
        repo.failure = DaemonError(message: "isn't a worktree", code: "invalid")
        await m.read()
        #expect(m.worktree == nil)
    }

    @Test func byFolderTheArrowsCloseOpenAndGoThroughThem() async {
        let paths = ["app/Sources/Main/a.swift", "app/Sources/Main/b.swift", "app/z.swift", "docs/deep/er/x.md", "top.swift"]
        let repo = FakeRepo(paths.map { ChangedFile(path: $0, uncommitted: $0.hasSuffix("b.swift")) })
        let m = model(repo)
        await m.read()
        #expect(m.rows.map(\.name) == paths && m.rows.map(\.uncommitted) == [false, true, false, false, false])
        m.setFolders(true)
        func rows() -> [String] {
            m.rows.map { "\(m.isAt($0) ? ">" : " ")\($0.uncommitted ? "*" : " ")\(String(repeating: "  ", count: $0.depth))\($0.name)\($0.file != nil ? "" : $0.closed ? "/ +" : "/")" }
        }
        #expect(rows() == [" *app/", " *  Sources/Main/", ">     a.swift", " *    b.swift", "    z.swift", "  docs/deep/er/", "    x.md", "  top.swift"])
        await m.left()
        await m.left()
        #expect(rows().prefix(3) == [" *app/", ">*  Sources/Main/ +", "    z.swift"])
        #expect(m.path == "app/Sources/Main/a.swift", "its diff still shows")
        await m.left()
        await m.left()
        #expect(rows() == [">*app/ +", "  docs/deep/er/", "    x.md", "  top.swift"])
        await m.step(2)
        #expect(m.folder.isEmpty && m.path == "docs/deep/er/x.md")
        await m.step(-5)
        await m.right() // opens it
        await m.right() // goes into it
        #expect(m.folder == "app/Sources/Main/" && m.path == "docs/deep/er/x.md")
        await m.right()
        await m.right()
        #expect(m.path == "app/Sources/Main/a.swift")
        // A folder that's gone leaves the cursor on the file.
        m.fold("docs/deep/er/", closed: true)
        repo.files = [ChangedFile(path: "top.swift")]
        await m.read()
        #expect(m.folder.isEmpty && m.path == "top.swift" && rows() == ["> top.swift"])
    }

    @Test func aFailureIsSaidAndOnlyClearsWhatIsntTrueNow() async {
        let repo = FakeRepo([file("a", "1")])
        let m = model(repo)
        await m.read()
        repo.failure = DaemonError(message: "the daemon isn't running")
        await m.read()
        #expect(m.problem == "the daemon isn't running" && m.diff != nil)
        repo.failure = DaemonError(message: "/w isn't in a git repository", code: "not_supported")
        await m.read()
        #expect(m.problem == "/w isn't in a git repository" && m.diff == nil && m.file == nil)
        repo.failure = nil
        await m.read()
        #expect(m.problem == nil && m.file != nil)
    }

    @Test func itIsReadAgainOnlyWhileItShows() async throws {
        let repo = FakeRepo([])
        var visible = true
        let m = model(repo, every: .milliseconds(5)) { visible }
        m.start()
        for _ in 0..<400 where repo.asked.count < 3 { try await Task.sleep(for: .milliseconds(5)) }
        #expect(repo.asked.count >= 3)
        visible = false
        try await Task.sleep(for: .milliseconds(50))
        let count = repo.asked.count
        try await Task.sleep(for: .milliseconds(50))
        #expect(repo.asked.count == count)
        visible = true
        for _ in 0..<400 where repo.asked.count == count { try await Task.sleep(for: .milliseconds(5)) }
        #expect(repo.asked.count > count)
        m.stop()
    }

    @Test func thePanelRemembersItsSizesAndWhetherItsOpen() throws {
        let name = "changes-\(UUID().uuidString)"
        let defaults = try #require(UserDefaults(suiteName: name))
        defer { defaults.removePersistentDomain(forName: name) }
        let first = ChangesPanelState(defaults: defaults)
        #expect(!first.isOpen && !first.folders)
        first.isOpen = true
        first.width = 600
        first.filesHeight = 90
        first.folders = true
        let next = ChangesPanelState(defaults: defaults)
        #expect(next.isOpen && next.width == 600 && next.filesHeight == 90)
        #expect(next.folders)
    }
}

/// Two blocks: a change with an empty line and an emoji, then one added line.
private let sample = ChangedFile(path: "src/a.swift", hunks: [
    DiffHunk(header: "@@ -1,2 +1,3 @@", lines: [
        DiffLine(kind: "context", old: 1, new: 1, text: "one 👋"), DiffLine(kind: "delete", old: 2, text: "two"),
        DiffLine(kind: "add", new: 2, text: ""), DiffLine(kind: "add", new: 3, text: "three\r"),
    ]),
    DiffHunk(header: "@@ -9 +10 @@", lines: [DiffLine(kind: "add", new: 10, text: "ten")]),
])

@Suite @MainActor
struct DiffTextTests {
    private let diff = DiffText(sample)

    private func range(of text: String) -> NSRange { (diff.text as NSString).range(of: text) }

    @Test func eachLineHasItsPlaceInTheText() {
        #expect(diff.rows.count == 7)
        #expect(diff.rows.map { (diff.text as NSString).substring(with: $0.range) }
            == ["@@ -1,2 +1,3 @@", "one 👋", "two", "", "three ", "@@ -9 +10 @@", "ten"])
        #expect(diff.row(at: range(of: "two").location + 1) == 2)
        #expect(diff.row(at: 10_000) == nil && DiffText(ChangedFile(path: "x")).row(at: 0) == nil)
    }

    @Test func aSelectionIsTheLinesItTouches() {
        let two = range(of: "two"), three = range(of: "three")
        let across = NSRange(location: two.location + 1, length: three.location + 2 - two.location - 1)
        #expect(diff.lines(in: across).map(\.text) == ["two", "", "three\r"], "the empty one too")
        #expect(diff.lines(in: range(of: "@@ -9")).isEmpty, "a header isn't a line")
        #expect(diff.lines(in: NSRange(location: two.location, length: 0)).isEmpty)
        #expect(diff.lines(in: NSRange(location: 0, length: diff.text.utf16.count)).count == 5)
    }

    @Test func aBlockIsTheLinesUnderItsHeader() {
        #expect(diff.block(at: range(of: "@@ -9").location).map(\.text) == ["ten"])
        #expect(diff.block(at: range(of: "two").location).count == 4)
        #expect(diff.block(at: 10_000).isEmpty)
    }

    @Test func theMenuAsksAboutTheSelectionTheBlockAndTheFile() throws {
        let view = DiffTextView.make()
        view.show(sample, theme: .shared)
        var asked: [[String]?] = []
        view.explain = { asked.append($0?.map(\.text)) }
        view.asks = true
        let at = range(of: "two").location
        #expect(view.menu(at: at).items.map(\.title) == ["Explain This Block", "Explain File", "", "Copy Path"])
        view.setSelectedRange(range(of: "two"))
        let menu = view.menu(at: at)
        #expect(menu.items.map(\.title) == ["Explain Selected Line", "Explain This Block", "Explain File", "", "Copy", "Copy Path"])
        for item in menu.items.prefix(3) { (item.representedObject as? MenuAction)?.fire() }
        #expect(asked == [["two"], ["one 👋", "two", "", "three\r"], nil])
        // A terminal has no agent to ask.
        view.asks = false
        #expect(view.menu(at: at).items.prefix(3).allSatisfy { !$0.isEnabled })
        // The same diff again leaves the selection; a newer one clears it.
        view.show(sample, theme: .shared)
        #expect(view.selectedRange().length == 3)
        view.show(ChangedFile(path: "src/a.swift", hunks: [sample.hunks[1]]), theme: .shared)
        #expect(view.selectedRange().length == 0 && view.string == "@@ -9 +10 @@\nten\n")
        var left = false
        view.leave = { left = true }
        view.cancelOperation(nil)
        #expect(left)
    }
}

@Test func aChangedFileSaysWhatItIs() {
    let f = ChangedFile(path: "docs/new name.md", oldPath: "docs/old.md", status: "renamed")
    #expect(f.name == "new name.md" && f.folder == "docs/" && f.mark == "R" && f.statusText == "renamed from docs/old.md")
    #expect(f.whyEmpty == "Renamed from docs/old.md, with no other changes.")
    let new = ChangedFile(path: "a", status: "added", untracked: true)
    #expect(new.mark == "?" && new.folder.isEmpty && new.statusText == "new, not in git yet" && new.whyEmpty == "An empty file.")
    #expect(ChangedFile(path: "a", status: "reverted").whyEmpty?.contains("undoes") == true && ChangedFile(path: "a", status: "reverted").mark == "=")
    #expect(ChangedFile(path: "a").whyEmpty == "Only the file's mode changed.")
    #expect(ChangedFile(path: "a", binary: true).whyEmpty == "A binary file: its changes can't be shown.")
    #expect(ChangedFile(path: "a", truncated: true).whyEmpty == "Too large to show.")
    #expect(ChangedFile(path: "a", status: "from-a-newer-acmd").mark == "•" && file("a", "1").whyEmpty == nil)
}
