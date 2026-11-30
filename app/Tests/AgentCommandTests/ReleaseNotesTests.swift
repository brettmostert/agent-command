import Foundation
import Testing

@testable import AgentCommand

/// The release notes as acmd writes them (internal/releasenotes/testdata): a
/// field renamed on either side fails here and in Go's tests.
private func fixture() throws -> [Release] {
    let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
        .deletingLastPathComponent().deletingLastPathComponent()
    let data = try Data(contentsOf: root.appendingPathComponent("internal/releasenotes/testdata/release-notes.json"))
    return try JSONDecoder().decode([Release].self, from: data)
}

private func defaults() throws -> UserDefaults {
    try #require(UserDefaults(suiteName: "acmd.tests.release-notes.\(UUID().uuidString)"))
}

private func notes(_ version: String, seen: String?, _ d: UserDefaults, shown: Bool = true) throws -> ReleaseNotesModel {
    if let seen { d.set(seen, forKey: ReleaseNotesModel.lastSeenKey) }
    let pref = ReleaseNotesPreference(defaults: d)
    pref.shown = shown
    return ReleaseNotesModel(releases: try fixture(), version: version, defaults: d, preference: pref)
}

@Test func theNotesDecodeAsAcmdWritesThem() throws {
    let releases = try fixture()
    #expect(releases.map(\.version) == ["0.3.0", "0.2.1", "0.1.0"])
    let r = releases[0]
    #expect(r.date == "2026-11-28" && r.url.hasSuffix("/releases/tag/v0.3.0"))
    #expect(r.breaking.count == 2 && r.breaking[0].pr == 224 && r.breaking[0].linkTitle == "#224")
    #expect(r.breaking[1].url == nil && r.breaking[1].linkTitle == nil, "a breaking note without a PR links nothing")
    #expect(r.changes[1].scope == "app" && r.changes[1].pr == nil && r.changes[1].linkTitle == "commit")
    #expect(r.sections.map(\.title) == ["Features", "Fixes"])
    #expect(releases[1].sections.map(\.title) == ["Performance", "Reverts"] && releases[1].breaking.isEmpty)
}

@Test func afterAnUpdateTheNewVersionsShowFirstThenTheRest() throws {
    let d = try defaults()
    let m = try notes("0.3.0", seen: "0.1.0", d)
    #expect(m.shouldShowAfterLaunch(ranBefore: true))
    #expect(m.afterUpdate && m.dontShowAgain, "ticked by default")
    #expect(m.new.map(\.version) == ["0.3.0", "0.2.1"])
    #expect(m.older.map(\.version) == ["0.1.0"])
}

@Test func closedTickedTheyDontComeBackUntilTheNextUpdate() throws {
    let d = try defaults()
    let m = try notes("0.2.1", seen: "0.1.0", d)
    #expect(m.shouldShowAfterLaunch(ranBefore: true))
    #expect(m.new.map(\.version) == ["0.2.1"], "not the versions after this one")
    m.closed()
    #expect(d.string(forKey: ReleaseNotesModel.lastSeenKey) == "0.2.1")
    #expect(try !notes("0.2.1", seen: nil, d).shouldShowAfterLaunch(ranBefore: true), "seen")
    let next = try notes("0.3.0", seen: nil, d)
    #expect(next.shouldShowAfterLaunch(ranBefore: true) && next.new.map(\.version) == ["0.3.0"])
}

@Test func closedUntickedTheyShowAgainNextLaunch() throws {
    let d = try defaults()
    let m = try notes("0.3.0", seen: "0.2.1", d)
    #expect(m.shouldShowAfterLaunch(ranBefore: true))
    m.dontShowAgain = false
    m.closed()
    #expect(d.string(forKey: ReleaseNotesModel.lastSeenKey) == "0.2.1")
    #expect(try notes("0.3.0", seen: nil, d).shouldShowAfterLaunch(ranBefore: true))
}

@Test func aFreshInstallOnlyRecordsItsVersion() throws {
    let d = try defaults()
    #expect(try !notes("0.3.0", seen: nil, d).shouldShowAfterLaunch(ranBefore: false))
    #expect(d.string(forKey: ReleaseNotesModel.lastSeenKey) == "0.3.0")
}

@Test func updatedFromAnAppWithoutReleaseNotesItShowsThisVersions() throws {
    let d = try defaults()
    let m = try notes("0.2.1", seen: nil, d)
    #expect(m.shouldShowAfterLaunch(ranBefore: true))
    #expect(m.new.map(\.version) == ["0.2.1"], "the version before isn't known")
    #expect(m.older.map(\.version) == ["0.3.0", "0.1.0"])
    m.closed()
    #expect(try !notes("0.2.1", seen: nil, d).shouldShowAfterLaunch(ranBefore: true), "seen")
}

@Test func aDevBuildNeverShowsThemNorRecordsAVersion() throws {
    let d = try defaults()
    for version in ["0.3.0-2-gabc1234-dirty", "app", "v0.3.0", "0.3"] {
        #expect(try !notes(version, seen: "0.1.0", d).shouldShowAfterLaunch(ranBefore: true), "\(version)")
    }
    #expect(d.string(forKey: ReleaseNotesModel.lastSeenKey) == "0.1.0")
    // A dev build's version left there by an older app counts as none.
    d.set("0.2.0-1-gabc", forKey: ReleaseNotesModel.lastSeenKey)
    #expect(try !notes("0.3.0", seen: nil, d).shouldShowAfterLaunch(ranBefore: false))
    #expect(d.string(forKey: ReleaseNotesModel.lastSeenKey) == "0.3.0")
}

@Test func theSameOrAnOlderVersionShowsNothing() throws {
    let d = try defaults()
    #expect(try !notes("0.2.1", seen: "0.2.1", d).shouldShowAfterLaunch(ranBefore: true))
    #expect(try !notes("0.2.1", seen: "0.10.0", d).shouldShowAfterLaunch(ranBefore: true), "compared by number, not as text")
    #expect(d.string(forKey: ReleaseNotesModel.lastSeenKey) == "0.10.0", "a downgrade keeps what was seen")
}

@Test func turnedOffInSettingsTheyNeverOpenByThemselves() throws {
    let d = try defaults()
    #expect(try !notes("0.3.0", seen: "0.1.0", d, shown: false).shouldShowAfterLaunch(ranBefore: true))
    #expect(d.string(forKey: ReleaseNotesModel.lastSeenKey) == "0.3.0", "so turning it on later doesn't show old news")
    #expect(!ReleaseNotesPreference(defaults: d).shown, "kept")
    #expect(ReleaseNotesPreference(defaults: try defaults()).shown, "on by default")
}

@Test func openedFromTheMenuTheyShowEverythingAndRecordNothing() throws {
    let d = try defaults()
    let m = try notes("0.3.0", seen: "0.1.0", d)
    #expect(m.new.isEmpty && !m.afterUpdate)
    #expect(m.older.map(\.version) == ["0.3.0", "0.2.1", "0.1.0"])
    m.closed()
    #expect(d.string(forKey: ReleaseNotesModel.lastSeenKey) == "0.1.0")
}

@Test func aBuildWithoutNotesHasNone() {
    #expect(ReleaseNotesModel.bundled(Bundle(for: BundleMarker.self)).isEmpty)
}

private final class BundleMarker {}

@Test func aChangesInlineMarkdownShowsAndItsCodeIsColored() {
    let text = ReleaseNotesView.inline("Use `acmd list` **now**", code: .yellow)
    #expect(String(text.characters) == "Use acmd list now")
    let code = text.runs.first { $0.inlinePresentationIntent?.contains(.code) == true }
    #expect(code?.foregroundColor == .yellow)
}

@Test func aChangesScopeComesFirst() throws {
    let change = try fixture()[0].changes[1]
    #expect(String(ReleaseNotesView.line(change, dim: .gray, code: .yellow).characters) == "app: mark Claude rows (PAN-39)")
    let plain = try fixture()[0].changes[0]
    #expect(String(ReleaseNotesView.line(plain, dim: .gray, code: .yellow).characters) == "session.list replaces conversations")
}

@Test func theAppReadsTheNotesItsBuildPutInIt() throws {
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent("acmd-notes-\(UUID().uuidString)")
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: dir) }
    let root = URL(fileURLWithPath: #filePath).deletingLastPathComponent().deletingLastPathComponent()
        .deletingLastPathComponent().deletingLastPathComponent()
    // Only what a release has: a release without breaking changes leaves them out.
    var data = Data(#"[{"version":"0.2.0","date":"2026-11-02","url":"u","changes":[{"kind":"fix","text":"t"}]},"#.utf8)
    data.append(try Data(contentsOf: root.appendingPathComponent("internal/releasenotes/testdata/release-notes.json")).dropFirst())
    try data.write(to: dir.appendingPathComponent("release-notes.json"))
    let bundle = try #require(Bundle(path: dir.path))
    let releases = ReleaseNotesModel.bundled(bundle)
    #expect(releases.map(\.version) == ["0.2.0", "0.3.0", "0.2.1", "0.1.0"])
    #expect(releases[0].breaking.isEmpty && releases[0].changes.first?.text == "t")
}
