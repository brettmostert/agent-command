import Foundation
import Testing

@testable import AgentCommand

// ⇧⌘N can start a session in a new worktree (PAN-246): off by default, ⌘B
// turns it on and names its branch.

@MainActor @Test func aNewSessionsWorktreeIsOffUntilAskedFor() {
    let p = NewSessionPicker(hosts: [], offersWorktree: true)
    #expect(!p.worktree && p.worktreeRequest == nil && p.worktreeTitle == "Off")
    #expect(p.handle(NewSessionPicker.worktreeKey!) && p.worktree && p.namingBranch, "⌘B: on, and naming its branch")
    #expect(p.worktreeRequest == "" && p.worktreeTitle == "In a new worktree, on acmd/<the session's name>")
    p.branch = " fix-login "
    #expect(p.worktreeRequest == "fix-login" && p.worktreeTitle == "In a new worktree, on acmd/fix-login")
    #expect(!p.handle(NewSessionPicker.groupKey!), "no group list while naming the branch")
    #expect(p.handle(NewSessionPicker.worktreeKey!) && p.worktree && !p.namingBranch, "⌘B again: done naming")
    #expect(p.handle(NewSessionPicker.worktreeKey!) && !p.worktree && p.branch.isEmpty && p.worktreeRequest == nil, "and again: off")
    p.toggleWorktree()
    p.stopNamingBranch()
    #expect(p.worktree && !p.namingBranch && p.worktreeRequest == "")
}

@MainActor @Test func aSplitOffersNoWorktree() {
    let p = NewSessionPicker(hosts: [])
    #expect(!p.offersWorktree && !p.handle(NewSessionPicker.worktreeKey!) && !p.worktree)
}

@MainActor @Test func namingABranchKeepsTabForItsText() {
    let p = NewSessionPicker(hosts: ["studio"], offersWorktree: true)
    p.toggleWorktree()
    #expect(!p.handle(KeyCombo("tab")!) && p.host == nil, "tab doesn't move the host while the branch is named")
    p.stopNamingBranch()
    #expect(p.handle(KeyCombo("tab")!) && p.host == "studio")
}
