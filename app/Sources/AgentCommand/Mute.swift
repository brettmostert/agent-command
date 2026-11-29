import Foundation

/// What this app has muted: sessions by id, and groups by key (SessionGroup.key).
/// A muted session never opens the popup or posts a banner here. It still shows
/// in the Inbox and the sidebar, and still counts towards the Dock badge. The
/// app keeps it, as it keeps collapse: the daemon and other clients don't see it.
nonisolated struct MuteList: Codable, Equatable {
    var sessions: Set<String> = []
    var groups: Set<String> = []

    /// Why a session or group is muted.
    enum Reason: Equatable {
        /// It's muted itself.
        case itself
        /// Its group, or that group's parent, is muted.
        case group
    }

    /// Why the session is muted, or nil when it isn't. A group mutes every
    /// session in it, and the groups inside it.
    func reason(session: Session, groups all: [SessionGroup]) -> Reason? {
        if sessions.contains(session.id) { return .itself }
        guard let key = session.groupKey else { return nil }
        return groupMuted(key, groups: all) ? .group : nil
    }

    /// Why the group is muted, or nil when it isn't.
    func reason(group: SessionGroup, groups all: [SessionGroup]) -> Reason? {
        if groups.contains(group.key) { return .itself }
        guard let parent = group.parentKey else { return nil }
        return groupMuted(parent, groups: all) ? .group : nil
    }

    /// Whether the group with key is muted, itself or by a group it's in.
    private func groupMuted(_ key: String, groups all: [SessionGroup]) -> Bool {
        var next: String? = key
        var seen: Set<String> = []
        while let key = next, seen.insert(key).inserted {
            if groups.contains(key) { return true }
            next = all.first { $0.key == key }?.parentKey
        }
        return false
    }

    mutating func setSession(_ id: String, muted: Bool) {
        if muted { sessions.insert(id) } else { sessions.remove(id) }
    }

    mutating func setGroup(_ key: String, muted: Bool) {
        if muted { groups.insert(key) } else { groups.remove(key) }
    }

    /// What the checkbox says where a group, folder or session is made.
    static let checkboxTitle = "Mute notifications"

    static let key = "muted"

    static func load(_ defaults: UserDefaults = .standard) -> MuteList {
        guard let data = defaults.data(forKey: key), let saved = try? JSONDecoder().decode(MuteList.self, from: data) else {
            return MuteList()
        }
        return saved
    }

    func save(_ defaults: UserDefaults = .standard) {
        if let data = try? JSONEncoder().encode(self) { defaults.set(data, forKey: Self.key) }
    }
}
