import AppKit
import Foundation
import Testing

@testable import AgentCommand

extension UsesSharedSpeech {
    @Suite @MainActor
    struct SessionStoreTests {
        private func store(_ ids: [String] = ["a", "b", "c", "d"]) throws -> SessionStore {
            _ = NSApplication.shared
            let store = SessionStore()
            store.sessions = try ids.map { try makeSession(id: $0, claude: "c-\($0)") }
            return store
        }

        private func snapshot(_ fields: [String: Any]) throws -> Snapshot {
            try JSONDecoder().decode(Snapshot.self, from: JSONSerialization.data(withJSONObject: fields))
        }

        private func hosted(_ id: String, status: String = "done") -> [String: Any] {
            ["id": id, "name": id, "cwd": "/tmp", "status": status, "kind": "hosted", "unseen": false, "harness_kind": "claude", "claude_session_id": "c"]
        }

        private func item(_ id: Int) -> [String: Any] {
            ["id": id, "session_id": "a", "kind": "done", "state": "open"]
        }

        // MARK: The sidebar's keyboard

        @Test func theCursorStartsOnTheSelectedSessionAndStopsAtTheEnds() throws {
            let s = try store()
            s.reflect(selected: "b", visible: ["b"], closed: [])
            s.setSidebarFocused(true)
            #expect(s.cursorID == "b")
            s.moveCursor(by: -1)
            s.moveCursor(by: -1)
            #expect(s.cursorID == "a")
            s.moveCursor(by: 10)
            #expect(s.cursorID == "d")
            s.setCursor("gone")
            s.moveCursor(by: 1)
            #expect(s.cursorID == "a", "lost, it starts again from the top")
        }

        @Test func movingTheCursorShowsNothingAndAClickShowsWithoutResuming() throws {
            let s = try grouped()
            var opened: [String?] = [], looked: [String] = []
            s.onSelect = { opened.append($0?.id) }
            s.onLook = { looked.append($0) }
            s.reflect(selected: "b", visible: ["b"], closed: [])
            s.setSidebarFocused(true)
            for step in [1, 1, -1, -1, -1] { s.moveCursor(by: step) }
            #expect(s.selectedID == "b" && opened.isEmpty && looked.isEmpty, "only Return switches")
            s.selectGroup("ops")
            s.look(at: "c")
            #expect(looked == ["c"] && opened.isEmpty, "opening is what resumes")
            #expect(s.selectedGroupKey == nil, "the session's group is the context again")
        }

        @Test func withNothingSelectedTheCursorStartsAtTheTop() throws {
            let s = try store()
            s.setSidebarFocused(true)
            #expect(s.cursorID == "a")
            let empty = try store([])
            empty.moveCursor(by: 1)
            #expect(empty.cursorID == nil)
        }

        /// A store with groups web and ops: a and b in web, c in ops, d in no group.
        private func grouped() throws -> SessionStore {
            let s = try store()
            s.defaults = try #require(UserDefaults(suiteName: "acmd.tests.\(UUID().uuidString)"))
            s.options = SidebarOptions()
            for (i, group) in ["web", "web", "ops", nil].enumerated() { s.sessions[i].groupID = group }
            s.groups = [SessionGroup(id: "web", name: "web", order: 10), SessionGroup(id: "ops", name: "ops", order: 20)]
            return s
        }

        @Test func withNothingSelectedTheCursorStartsOnTheFirstSessionNotAHeader() throws {
            let s = try grouped()
            s.setSidebarFocused(true)
            #expect(s.cursorID == "a" && s.selectedGroupKey == nil, "taking the keyboard selects nothing")
            s.moveCursor(by: -1)
            #expect(s.cursorID == "group:web" && s.selectedGroupKey == "web", "↑ still reaches the header")
        }

        @Test func aHeaderIsSelectedAndTheCursorStopsOnIt() throws {
            let s = try grouped()
            #expect(s.cursorIDs == ["group:web", "a", "b", "group:ops", "c", "d"], "No group isn't a stop")
            s.selectGroup("web")
            #expect(s.selectedGroupKey == "web" && s.cursorID == "group:web" && s.newSessionGroup?.id == "web")
            s.moveCursor(by: 1)
            #expect(s.cursorID == "a" && s.selectedGroupKey == nil, "a session's row takes over")
            s.moveCursor(by: 2)
            #expect(s.cursorID == "group:ops" && s.selectedGroupKey == "ops")
            s.setSidebarFocused(true)
            #expect(s.cursorID == "group:ops", "the sidebar comes back to the group selected")
            s.selectedID = "a"
            #expect(s.selectedGroupKey == nil && s.newSessionGroup?.id == "web", "showing a session makes its group the context")
            s.selectedID = "d"
            #expect(s.newSessionGroup == nil, "a session in no group: no group")
            #expect(s.newSessionPlace == NewSessionPlace(host: "", path: s.selected?.cwd, group: nil), "⌘N starts in its folder")
        }

        @Test func focusCollapsesTheOtherGroupsUntilYouLeave() throws {
            let s = try grouped()
            s.focusGroup("web")
            #expect(s.focusedGroup?.id == "web" && s.sidebarIDs == ["a", "b", "d"], "ops is collapsed; No group never is")
            #expect(s.newSessionGroup?.id == "web", "with nothing selected, ⌘N starts in the focused group")
            s.focusGroup(nil)
            #expect(s.focusedGroup == nil && s.sidebarIDs == ["a", "b", "c", "d"])
            s.setCollapsed("web", true)
            #expect(s.sidebarIDs == ["c", "d"])
            s.moveToNoGroup([]) // nothing to move
            s.setCollapsed("web", false)
            #expect(s.sidebarIDs.count == 4)
        }

        @Test func aSetsRowsStayTogether() throws {
            let s = try store()
            s.sets = ["s1": ["a", "d"]]
            s.reflect(selected: nil, visible: [], closed: ["d"])
            #expect(s.sidebarIDs == ["a", "d", "b", "c"])
            #expect(s.closedIDs == ["d"] && s.setMembers == [["a", "d"]])
        }

        // MARK: Going to a session

        @Test func numbersCountDownTheSidebar() throws {
            let s = try store()
            s.sets = ["s1": ["a", "d"]]
            s.reflect(selected: nil, visible: [], closed: [])
            #expect(s.sessionID(number: 1) == "a")
            #expect(s.sessionID(number: 2) == "d", "a set's sessions are numbered together")
            #expect(s.sessionID(number: 4) == "c")
            #expect(s.sessionID(number: 5) == nil)
            #expect(s.sessionID(number: 0) == nil)
        }

        @Test func showingASessionMovesTheCursorOnlyWhenTheSidebarHasTheKeyboard() throws {
            let s = try store()
            var shown: [String?] = []
            s.onSelect = { shown.append($0?.id) }
            s.show("c")
            #expect(s.selectedID == "c" && shown == ["c"])
            #expect(s.cursorID == nil)
            s.setSidebarFocused(true)
            s.show("b")
            #expect(s.selectedID == "b" && s.cursorID == "b")
        }

        @Test func attentionGoesToWaitingThenErrorThenUnseenFinishedTurns() throws {
            let s = try store([])
            s.sessions = try [
                makeSession(id: "done-seen", status: "done"),
                makeSession(id: "done-new", status: "done", unseen: true),
                makeSession(id: "error", status: "error"),
                makeSession(id: "busy", status: "busy", unseen: true),
                makeSession(id: "wait1", status: "waiting"),
                makeSession(id: "wait2", status: "waiting"),
            ]
            #expect(s.attentionIDs == ["wait1", "wait2", "error", "done-new"])
            #expect(s.nextAttentionID == "wait1", "with nothing selected, the most urgent")
            s.reflect(selected: "busy", visible: [], closed: [])
            #expect(s.nextAttentionID == "wait1", "from a session that doesn't need you too")
            s.reflect(selected: "wait1", visible: [], closed: [])
            #expect(s.nextAttentionID == "wait2")
            s.reflect(selected: "done-new", visible: [], closed: [])
            #expect(s.nextAttentionID == "wait1", "it goes round")
        }

        @Test func theOneWaitingLongestComesFirstAndNothingWhenAllIsWell() throws {
            let s = try store([])
            s.sessions = try [
                makeSession(id: "w1", status: "waiting", since: "2026-11-20T09:05:00Z"),
                makeSession(id: "w2", status: "waiting", since: "2026-11-20T09:00:00.500Z"),
                makeSession(id: "e1", status: "error", since: "2026-11-20T08:00:00Z"),
            ]
            s.sets = ["s1": ["w1", "w2"]] // the sidebar's order doesn't count
            s.reflect(selected: nil, visible: [], closed: [])
            #expect(s.attentionIDs == ["w2", "w1", "e1"], "waiting before an error, however old; then the longest waiting")
            s.sessions = try [makeSession(id: "a", status: "busy"), makeSession(id: "b", status: "done")]
            #expect(s.nextAttentionID == nil)
            s.sessions = try [makeSession(id: "only", status: "error")]
            s.reflect(selected: "only", visible: [], closed: [])
            #expect(s.nextAttentionID == "only", "the one that needs you, even when it's showing")
        }

        @Test func actionsApplyToMarksThenTheCursorThenTheSelection() throws {
            let s = try store()
            s.reflect(selected: "c", visible: ["c"], closed: [])
            #expect(s.actionTargets.map(\.id) == ["c"], "the selection, with the keyboard elsewhere")
            s.setSidebarFocused(true)
            s.setCursor("d")
            #expect(s.actionTargets.map(\.id) == ["d"], "the cursor")
            s.toggleMarkAtCursor()
            s.setCursor("a")
            s.toggleMarkAtCursor()
            #expect(s.actionTargets.map(\.id) == ["a", "d"], "what's marked, in sidebar order")
            s.toggleMarkAtCursor()
            #expect(s.markedIDs == ["d"], "marking again unmarks")
        }

        @Test func aRightClickAppliesToItsRowUnlessItsMarked() throws {
            let s = try store()
            s.setSidebarFocused(true)
            s.setCursor("a")
            s.toggleMarkAtCursor()
            s.setCursor("b")
            s.toggleMarkAtCursor()
            #expect(s.actionTargets(forRow: try makeSession(id: "c")).map(\.id) == ["c"])
            #expect(s.actionTargets(forRow: try makeSession(id: "a")).map(\.id) == ["a", "b"])
        }

        @Test func marksOnlyLastWhileTheSidebarHasTheKeyboard() throws {
            let s = try store()
            #expect(s.sidebarState == nil)
            s.setSidebarFocused(true)
            s.toggleMarkAtCursor()
            let state = try #require(s.sidebarState)
            #expect(state.cursor == "a" && state.marks == ["a"])
            s.clearMarks()
            #expect(s.markedIDs.isEmpty)
            s.restoreSidebar(state)
            #expect(s.markedIDs == ["a"])
            s.setSidebarFocused(false)
            #expect(s.markedIDs.isEmpty)
        }

        @Test func noMarkWithoutACursor() throws {
            let s = try store()
            s.toggleMarkAtCursor()
            #expect(s.markedIDs.isEmpty)
        }

        // MARK: Asking the daemon

        @Test func renamingSeveralIsOneCall() throws {
            let s = try store()
            let fake = FakeCalls()
            s.mutations = fake
            s.rename(Array(s.sessions.prefix(2)), to: "work")
            #expect(fake.ops == ["mutate"] && fake.last["kind"] as? String == "session.rename")
            #expect(targetIDs(fake.last) == ["a", "b"] && fake.last["text"] as? String == "work", "the daemon numbers them")
        }

        @Test func whatDidntChangeIsSaid() throws {
            let s = try store()
            let fake = FakeCalls()
            s.mutations = fake
            fake.replies["mutate"] = ["results": [["id": "a", "ok": true], ["id": "b", "ok": false, "code": "host_unreachable",
                                                    "error": "studio can't be reached"]]]
            s.archive(Array(s.sessions.prefix(2)))
            #expect(s.problem == "Couldn't archive 1 of 2 sessions: studio can't be reached")
            fake.failures["mutate"] = "daemon not reachable"
            s.archive([s.sessions[0]])
            #expect(s.problem == "Couldn't archive the sessions: daemon not reachable")
            #expect(BatchResults(results: [.init(id: "x", ok: false, code: "invalid")]).problem("Couldn't move") == "Couldn't move the session: invalid")
            s.rename([], to: "x")
            #expect(fake.ops.count == 2, "nothing to change: no call")
        }

        @Test func archivingLeavesTheCursorOnTheNextRow() async throws {
            let daemon = try FakeDaemon()
            defer { daemon.stop() }
            let s = try store()
            s.setSidebarFocused(true)
            s.setCursor("b")
            s.toggleMarkAtCursor()
            s.mutations = FakeCalls()
            s.archive([try makeSession(id: "b"), try makeSession(id: "c")])
            #expect(s.cursorID == "d")
            #expect(s.markedIDs.isEmpty)
            s.setCursor("d")
            s.archive([try makeSession(id: "d")])
            #expect(s.cursorID == "c", "the last row falls back to the one above")
        }

        @Test func readingAndDismissingAskTheDaemon() async throws {
            let daemon = try FakeDaemon()
            defer { daemon.stop() }
            let s = try store()
            var finished = 0
            s.setInboxRead(7, true) { finished += 1 }
            s.dismissInbox(8) { finished += 1 }
            try await until { finished == 2 }
            let sent = daemon.received("mutate")
            #expect(sent.contains { $0["kind"] as? String == "inbox.read" && itemIDs($0) == [7] })
            #expect(sent.contains { $0["kind"] as? String == "inbox.dismiss" && itemIDs($0) == [8] })
        }

        @Test func anAnswerReachesTheDaemonOrSaysWhyNot() async throws {
            let daemon = try FakeDaemon()
            defer { daemon.stop() }
            let s = try store()
            var result: String??
            s.answerInbox(5, option: 2, text: nil) { result = .some($0) }
            try await until { result != nil }
            #expect(result == .some(nil))
            let sent = try #require(daemon.received("inbox.answer").first)
            #expect(sent["id"] as? Int == 5 && sent["option"] as? Int == 2)
            daemon.fail("inbox.answer", "it moved on")
            result = nil
            s.answerInbox(5, option: nil, text: "hello") { result = .some($0) }
            try await until { result != nil }
            #expect(result == .some("it moved on"))
            #expect(daemon.received("inbox.answer").last?["text"] as? String == "hello")
        }

        @Test func aFailedRequestShowsAProblem() async throws {
            let daemon = try FakeDaemon()
            defer { daemon.stop() }
            daemon.fail("mutate", "nope")
            let s = try store()
            s.dismissInbox(1)
            try await until { s.problem != nil }
            #expect(s.problem?.contains("nope") == true)
        }

        @Test func loadingTheInboxAsksForTheSession() async throws {
            let daemon = try FakeDaemon()
            defer { daemon.stop() }
            daemon.reply("inbox", ["items": [item(1), item(2)], "next_cursor": ""] as [String: Any])
            let s = try store()
            var loaded: [InboxItem]?
            s.loadInbox(session: "a") { loaded = $0 }
            try await until { loaded != nil }
            #expect(loaded?.map(\.id) == [1, 2])
            #expect(daemon.received("inbox").first?["session_id"] as? String == "a")
        }

        @Test func theGroupRequestsReachTheDaemon() async throws {
            let daemon = try FakeDaemon()
            defer { daemon.stop() }
            let s = try store(["a"])
            s.defaults = try #require(UserDefaults(suiteName: "acmd.tests.\(UUID().uuidString)"))
            s.publish(try snapshot([
                "sessions": [hosted("a").merging(["group_id": "web"]) { $1 }],
                "groups": [["id": "web", "type": "group", "name": "web"], ["id": "old", "type": "group", "name": "old", "archived_at": "2026-11-01T00:00:00Z"],
                           ["id": "docs", "type": "group", "name": "docs"]],
            ]))
            try await until("the groups") { s.allGroups.count == 3 }
            #expect(s.groups.map(\.id) == ["web", "docs"] && s.members(ofGroup: "web").map(\.id) == ["a"])

            s.selectGroup("web")
            s.focusGroup("web")
            s.archiveGroup("web")
            s.archiveGroup("nope") // not a group
            s.unarchiveGroup("old", sessions: true)
            s.unarchiveGroup("web", sessions: false) // it isn't archived
            try await until { daemon.received("mutate").count == 2 }
            let sent = daemon.received("mutate")
            #expect(sent[0]["kind"] as? String == "group.archive" && sent[0]["group_id"] as? String == "web")
            #expect(sent[1]["kind"] as? String == "group.unarchive" && sent[1]["group_id"] as? String == "old" && sent[1]["flag"] as? Bool == true)
            #expect(s.selectedGroupKey == nil, "an archived group isn't selected")

            // The next snapshot has web archived: focus on it ends.
            s.publish(try snapshot(["groups": [["id": "web", "type": "group", "name": "web", "archived_at": "2026-11-02T00:00:00Z"],
                                               ["id": "docs", "type": "group", "name": "docs"]]]))
            try await until("web archived") { s.groups.count == 1 }
            #expect(s.focusedGroup == nil && s.options.focused == nil)

            daemon.reply("mutate", ["id": "g2", "type": "group", "name": "infra"])
            var made: SessionGroup?
            s.createGroup("infra", on: "studio") { made = $0 }
            try await until { made != nil }
            #expect(made?.id == "g2" && daemon.received("mutate").last?["host"] as? String == "studio")

            daemon.reply("new", hosted("n"))
            s.newSession(harness: .terminal, in: "/work", group: "g2")
            try await until { s.selectedID == "n" }
            #expect(daemon.received("new").first?["group_id"] as? String == "g2")
        }

        @Test func theOtherRequestsReachTheDaemon() async throws {
            let daemon = try FakeDaemon()
            defer { daemon.stop() }
            daemon.reply("resume", hosted("a"))
            daemon.reply("new", hosted("n"))
            daemon.reply("session.list", ["items": [["id": "", "claude_session_id": "c1", "cwd": "/w", "last_event_at": "2026-11-07T10:00:00Z"]],
                                          "next_cursor": "", "unreached": ["mini"]] as [String: Any])
            let s = try store(["a"])

            var resumed = false
            s.resume("a") { resumed = true }
            try await until { resumed }
            #expect(daemon.received("resume").first.flatMap(targetIDs) == ["a"])

            s.saveLayout("{}")
            try await until { daemon.received("layout.set").first?["json"] as? String == "{}" }

            var resumable: [Session]?
            var unreached: [String] = []
            s.loadResumable { list, missed, _ in (resumable, unreached) = (list, missed) }
            try await until { resumable != nil }
            #expect(resumable?.map(\.claudeSessionID) == ["c1"] && unreached == ["mini"])
            let filter = daemon.received("session.list").first?["filter"] as? [String: Any]
            #expect(filter?["resumable"] as? Bool == true && filter?["archived"] as? Bool == true)

            s.archive("a")
            s.unarchive("a")
            try await until { daemon.received("mutate").count == 2 }
            #expect(daemon.received("mutate").allSatisfy { targetIDs($0) == ["a"] })

            s.newSession(harness: .terminal, in: "/work")
            try await until { s.selectedID == "n" }
            let new = try #require(daemon.received("new").first)
            #expect(new["cwd"] as? String == "/work" && new["harness_kind"] as? String == "terminal" && new["harness_id"] as? String == "")

            daemon.reply("new", hosted("r"))
            s.resume(ResumeTarget(agentID: "conv-1", harnessID: "h-agy", harnessKind: "antigravity"))
            try await until { s.selectedID == "r" }
            let request = try #require(daemon.received("new").last)
            #expect(request["resume"] as? String == "conv-1" && request["harness_kind"] as? String == "antigravity" &&
                    request["harness_id"] as? String == "h-agy")
            #expect(request["cwd"] as? String == "", "the folder comes from the agent's record")
            // On a host: there, by its agent id.
            daemon.reply("remote.new", hosted("q"))
            s.resume(ResumeTarget(agentID: "sess-2", host: "studio", harnessID: "theirs"))
            try await until { s.selectedID == "q" }
            let remote = try #require(daemon.received("remote.new").last)
            #expect(remote["host"] as? String == "studio" && remote["resume"] as? String == "sess-2" && remote["harness_id"] as? String == "theirs")
            // A stopped one as itself, on its host.
            daemon.reply("resume", hosted("p"))
            s.resume(ResumeTarget(sessionID: "p", agentID: "x", host: "studio", byID: true))
            try await until { s.selectedID == "p" }
            let byID = try #require(daemon.received("resume").last)
            #expect((byID["targets"] as? [[String: Any]])?.first?["host"] as? String == "studio")
        }

        @Test func aNewSessionCanBePlacedInstead() async throws {
            let daemon = try FakeDaemon()
            defer { daemon.stop() }
            daemon.reply("new", hosted("n"))
            let s = try store(["a"])
            s.reflect(selected: "a", visible: [], closed: [])
            var placed: String?
            s.newSession(harness: .claude, in: "/work") { placed = $0.id }
            try await until { placed != nil }
            #expect(placed == "n" && s.selectedID == "a", "whoever places it decides what's selected")
        }

        @Test func aFailedListSaysWhy() async throws {
            let daemon = try FakeDaemon()
            defer { daemon.stop() }
            daemon.fail("session.list", "can't read them")
            let s = try store(["a"])
            var message: String?
            s.loadResumable { _, _, error in message = error }
            try await until { message != nil }
            #expect(message == "can't read them")
        }

        // MARK: What the daemon says

        @Test func onlySessionsAcmdRunsAreListedInOrder() async throws {
            let s = try store([])
            var listed: Set<String>?
            s.onListChanged = { listed = $0 }
            s.publish(try snapshot(["sessions": [
                hosted("b"), hosted("a"), hosted("z", status: "archived"),
                ["id": "x", "name": "x", "cwd": "/", "status": "busy", "kind": "external", "unseen": false, "harness_kind": "claude", "claude_session_id": "c"],
            ]]))
            try await until { listed != nil }
            #expect(s.sessions.map(\.id) == ["a", "b"])
            #expect(s.archived.map(\.id) == ["z"])
            #expect(listed == ["a", "b"])
        }

        @Test func whatWasWaitingBeforeThisLaunchIsntNews() async throws {
            let s = try store([])
            var news: [[InboxKey]] = []
            var changes = 0
            var notices: [UInt64] = []
            s.onNewItems = { news.append($0.map(\.id)) }
            s.onInboxChanged = { changes += 1 }
            s.onNotices = { notices = $0.map(\.seq) }
            s.publish(try snapshot(["inbox": [item(1), item(2)]]))
            try await until { !s.queue.isEmpty }
            #expect(news.isEmpty && changes == 1)
            s.publish(try snapshot([
                "inbox": [item(2), item(3)],
                "notices": [["seq": 9, "session_id": "a", "kind": "done"]],
            ]))
            try await until { s.queue.count == 2 && s.queue.last?.id == 3 }
            #expect(news == [[3]] && changes == 2 && notices == [9])
            s.publish(try snapshot(["inbox": [item(2), item(3)]]))
            try await Task.sleep(for: .milliseconds(30))
            #expect(news == [[3]] && changes == 2, "nothing changed")
        }

        @Test func unreadIsCountedAndOnTheDock() async throws {
            let s = try store([])
            s.publish(try snapshot(["inbox": [
                ["id": 1, "session_id": "a", "kind": "done", "state": "open"],
                ["id": 2, "session_id": "b", "kind": "done", "state": "open"],
                ["id": 3, "session_id": "a", "kind": "done", "state": "open", "read": true],
            ]]))
            try await until { s.queue.count == 3 }
            #expect(s.unreadCount() == 2 && s.unreadCount(session: "a") == 1)
        }

        @Test func theLookupsFindSessions() async throws {
            let s = try store([])
            s.publish(try snapshot(["sessions": [hosted("a"), hosted("b"), hosted("z", status: "archived")]]))
            try await until { s.archived.count == 1 }
            s.reflect(selected: "b", visible: [], closed: [])
            #expect(s.selected?.id == "b")
            #expect(s.session(id: "a")?.id == "a" && s.session(id: "z")?.id == "z" && s.session(id: "q") == nil)
        }

        // MARK: Reading aloud

        @Test func thereIsNothingToReadWithoutAMessage() async throws {
            let daemon = try FakeDaemon()
            defer { daemon.stop() }
            daemon.reply("inbox", ["items": [] as [Any], "next_cursor": ""] as [String: Any])
            let s = try store()
            s.reflect(selected: "a", visible: [], closed: [])
            let speech = SpeechController.shared
            speech.stop()
            s.toggleReadingSelected()
            try await until { speech.failure != nil }
            #expect(speech.failure?.contains("hasn't sent a message") == true)
            speech.stop()
        }

        @Test func theLatestMessageIsTheOneRead() async throws {
            let daemon = try FakeDaemon()
            defer { daemon.stop() }
            daemon.reply("inbox", ["items": [item(2), item(1)], "next_cursor": ""] as [String: Any])
            let s = try store()
            s.reflect(selected: "a", visible: [], closed: [])
            let speech = SpeechController.shared
            speech.setEnabled(false)
            s.toggleReadingSelected()
            // With speech off, asking to read it is what shows this.
            try await until { speech.failure != nil }
            #expect(speech.failure?.contains("Speech is off") == true)
            #expect(daemon.received("inbox").first?["session_id"] as? String == "a")
            speech.stop()
        }

        @Test func nothingSelectedReadsNothing() throws {
            let s = try store()
            let speech = SpeechController.shared
            speech.stop()
            s.toggleReadingSelected()
            #expect(speech.failure == nil && !speech.isSpeaking)
        }
    }

    @Suite @MainActor
    struct AppNotifierTests {
        private func notice(_ seq: UInt64, kind: String = "done", session: String = "a", to: [String] = ["this-app"]) throws -> Notice {
            try JSONDecoder().decode(Notice.self, from: JSONSerialization.data(withJSONObject: [
                "seq": seq, "session_id": session, "kind": kind, "to": to,
            ] as [String: Any]))
        }

        @Test func noticesFromBeforeThisLaunchArentNews() throws {
            let n = AppNotifier()
            #expect(n.newNotices(in: [try notice(1), try notice(2)]).isEmpty)
            #expect(n.newNotices(in: [try notice(2), try notice(3)]).map(\.seq) == [3])
            #expect(n.newNotices(in: [try notice(3)]).isEmpty, "only once")
        }

        @Test func otherPartsOfTheAppAddWarnings() {
            let n = AppNotifier()
            let before = n.warnings.count
            var fixed = false
            n.moreWarnings = { [AppWarning(id: "wake", title: "t", detail: "d", fix: "f", actionTitle: "Turn On…", action: { fixed = true })] }
            #expect(n.warnings.count == before + 1)
            n.warnings.last?.action()
            #expect(fixed && n.warnings.last?.id == "wake")
        }

        @Test func noNoticesAtLaunchStillCountsFromTheStart() throws {
            let n = AppNotifier()
            #expect(n.newNotices(in: []).isEmpty)
            #expect(n.newNotices(in: [try notice(1)]).map(\.seq) == [1])
        }

        @Test func aRestartedDaemonCountsFromTheStartAgain() throws {
            let n = AppNotifier()
            _ = n.newNotices(in: [try notice(40)])
            #expect(n.newNotices(in: [try notice(1), try notice(2)]).map(\.seq) == [1, 2])
            #expect(n.newNotices(in: [try notice(3)]).map(\.seq) == [3])
        }

        @Test func aBannerIsForTheAppWhenYoureNotLookingAndThePopupWont() throws {
            let n = AppNotifier()
            n.clientID = "this-app"
            #expect(n.shouldShow(try notice(1)))
            #expect(!n.shouldShow(try notice(1, to: ["another-client"])), "the daemon chose another client")
            #expect(!n.shouldShow(try notice(1, to: [])), "the daemon showed it itself")
            n.isLooking = { $0 == "a" }
            #expect(!n.shouldShow(try notice(1, session: "a")))
            #expect(n.shouldShow(try notice(1, session: "b")))
            n.isLooking = { _ in false }
            n.popupShows = { $0 == "done" }
            #expect(!n.shouldShow(try notice(1, kind: "done")))
            #expect(n.shouldShow(try notice(1, kind: "waiting")))
        }

        @Test func warningsFollowThePermissions() throws {
            let n = AppNotifier()
            #expect(n.warnings.isEmpty)
            n.setPermission(turnedOff: true, badgeOff: true)
            #expect(n.warnings.map(\.id) == ["notifications", "dock-badge"])
            n.setPermission(turnedOff: false, badgeOff: true)
            #expect(n.warnings.map(\.id) == ["dock-badge"])
            n.setPermission(turnedOff: false, badgeOff: false)
            #expect(n.warnings.isEmpty, "fixed, so it's gone")
        }

        @Test func aDismissedWarningStaysListedAndIsKeptByTheDaemon() throws {
            var kept: Set<String> = []
            var restored = 0
            let n = AppNotifier()
            n.dismissed = { kept }
            n.onDismiss = { id, on in if on { kept.insert(id) } else { kept.remove(id) } }
            n.onRestore = { kept = []; restored += 1 }
            n.setPermission(turnedOff: false, badgeOff: true)
            let warning = try #require(n.warnings.first)
            #expect(!n.isDismissed(warning))
            n.setDismissed(warning, true)
            #expect(n.isDismissed(warning) && n.warnings.count == 1 && n.dismissedWarnings == ["dock-badge"])
            n.setDismissed(warning, false)
            #expect(!n.isDismissed(warning))
            n.setDismissed(warning, true)
            n.restoreDismissedWarnings()
            #expect(!n.isDismissed(warning) && restored == 1)
        }
    }
}
