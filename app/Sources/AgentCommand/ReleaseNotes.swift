import Foundation
import Observation

/// One version's release notes, as `acmd release-notes --json` writes them. The
/// app's build puts them in the app, from CHANGELOG.md: the app and acmd can be
/// at different versions, so the app keeps its own.
nonisolated struct Release: Decodable, Equatable, Identifiable, Sendable {
    let version: String
    let date: String
    /// The release's page on GitHub.
    let url: String
    /// What users should expect, when the release breaks something.
    let breaking: [ReleaseChange]
    let changes: [ReleaseChange]

    var id: String { version }

    enum CodingKeys: String, CodingKey { case version, date, url, breaking, changes }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        version = try c.decode(String.self, forKey: .version)
        date = try c.decode(String.self, forKey: .date)
        url = try c.decode(String.self, forKey: .url)
        breaking = try c.decodeIfPresent([ReleaseChange].self, forKey: .breaking) ?? []
        changes = try c.decodeIfPresent([ReleaseChange].self, forKey: .changes) ?? []
    }

    /// The changes in the order they're shown: features, fixes, then the rest.
    var sections: [(title: String, changes: [ReleaseChange])] {
        let kinds = [("feature", "Features"), ("fix", "Fixes"), ("performance", "Performance"), ("revert", "Reverts")]
        return kinds.compactMap { kind, title in
            let list = changes.filter { $0.kind == kind }
            return list.isEmpty ? nil : (title, list)
        }
    }
}

nonisolated struct ReleaseChange: Decodable, Equatable, Sendable {
    let kind: String
    let scope: String?
    /// Inline Markdown.
    let text: String
    let pr: Int?
    /// The PR's page, or the commit's when there's no PR.
    let url: String?

    /// What the link says: the PR's number, or "commit".
    var linkTitle: String? {
        guard url != nil else { return nil }
        return pr.map { "#\($0)" } ?? "commit"
    }
}

/// Which release notes to show, and when. After an update, the notes show once:
/// with "Don't show again" ticked (the default), closing them marks this version
/// seen. Unticked, they show again at the next launch. A fresh install only
/// records its version, and a build that isn't X.Y.Z (a dev build) does nothing.
@Observable final class ReleaseNotesModel {
    static let lastSeenKey = "releaseNotes.lastSeen"

    /// Every version's notes, newest first.
    let releases: [Release]
    /// The versions new since the last one seen, newest first. Empty when opened
    /// from the menu.
    private(set) var new: [Release] = []
    /// Whether these notes opened by themselves, after an update.
    private(set) var afterUpdate = false
    var dontShowAgain = true

    @ObservationIgnored private let defaults: UserDefaults
    @ObservationIgnored private let version: String
    @ObservationIgnored private let preference: ReleaseNotesPreference

    init(releases: [Release], version: String = DaemonConnection.appVersion, defaults: UserDefaults = .standard,
         preference: ReleaseNotesPreference = .shared) {
        self.releases = releases
        self.version = version
        self.defaults = defaults
        self.preference = preference
    }

    /// The notes built into the app. None in a build without them, such as the tests'.
    static func bundled(_ bundle: Bundle = .main) -> [Release] {
        guard let url = bundle.url(forResource: "release-notes", withExtension: "json"),
              let data = try? Data(contentsOf: url) else { return [] }
        return (try? JSONDecoder().decode([Release].self, from: data)) ?? []
    }

    /// Whether the app had run before this launch: it keeps a client id from its
    /// first. main.swift reads it before anything else can make one.
    static var appRanBefore = false

    /// At launch: says whether the notes should open by themselves, and records a
    /// first version. An app that ran before but has no version seen was updated
    /// from one without release notes: it shows this version's.
    func shouldShowAfterLaunch(ranBefore: Bool = ReleaseNotesModel.appRanBefore) -> Bool {
        guard Self.isRelease(version) else { return false }
        let seen = defaults.string(forKey: Self.lastSeenKey).flatMap { Self.isRelease($0) ? $0 : nil }
        if seen == nil && !ranBefore {
            defaults.set(version, forKey: Self.lastSeenKey) // a fresh install has nothing to catch up on
            return false
        }
        if let seen, Self.compare(version, seen) != .orderedDescending { return false }
        guard preference.shown else {
            defaults.set(version, forKey: Self.lastSeenKey)
            return false
        }
        new = releases.filter { r in
            guard Self.compare(r.version, version) != .orderedDescending else { return false }
            guard let seen else { return r.version == version }
            return Self.compare(r.version, seen) == .orderedDescending
        }
        afterUpdate = true
        dontShowAgain = true
        return true
    }

    /// The notes are closed, however: by their button, Escape, or another popup.
    func closed() {
        if afterUpdate && dontShowAgain {
            defaults.set(version, forKey: Self.lastSeenKey)
        }
    }

    /// The rest of the history, below what's new.
    var older: [Release] {
        let shown = Set(new.map(\.version))
        return releases.filter { !shown.contains($0.version) }
    }

    /// X.Y.Z, a release's version: not a dev build's (0.103.3-5-gabc1234-dirty).
    static func isRelease(_ v: String) -> Bool {
        let parts = v.split(separator: ".", omittingEmptySubsequences: false)
        return parts.count == 3 && parts.allSatisfy { !$0.isEmpty && $0.allSatisfy(\.isASCII) && $0.allSatisfy(\.isNumber) }
    }

    static func compare(_ a: String, _ b: String) -> ComparisonResult {
        a.compare(b, options: .numeric)
    }
}

/// Whether the release notes open by themselves after an update. On by default.
@Observable final class ReleaseNotesPreference {
    static let shared = ReleaseNotesPreference(defaults: .standard)
    static let key = "releaseNotes.showAfterUpdates"

    var shown: Bool {
        didSet { defaults.set(shown, forKey: Self.key) }
    }

    @ObservationIgnored private let defaults: UserDefaults

    init(defaults: UserDefaults) {
        self.defaults = defaults
        shown = defaults.object(forKey: Self.key) as? Bool ?? true
    }
}
