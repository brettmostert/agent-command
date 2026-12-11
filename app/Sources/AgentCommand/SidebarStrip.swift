import Foundation

/// The collapsed sidebar: how many agents have each status, and how many
/// terminals there are.
nonisolated enum SidebarStrip {
    /// What an icon counts.
    enum Kind: Hashable, Identifiable {
        /// The agents with a status.
        case agents(String)
        /// Terminals with no agent running in them.
        case terminals

        var id: Self { self }

        init(_ session: Session) {
            guard session.runningAgent != nil else {
                self = .terminals
                return
            }
            self = .agents(SidebarStrip.statuses.contains(session.status) ? session.status : "unknown")
        }
    }

    struct Item: Equatable, Identifiable {
        let kind: Kind
        let count: Int
        var id: Kind { kind }

        /// Tells apart the statuses that share a color.
        var mark: String {
            guard case .agents(let status) = kind else { return "" }
            return switch status {
            case "waiting": "?"
            case "error": "!"
            case "busy": "▸"
            case "starting": "…"
            case "done": "✓"
            case "paused": "‖"
            case "finished": "■"
            default: "–"
            }
        }

        /// "2 agents waiting": what the icon means.
        var title: String {
            guard case .agents(let status) = kind else { return count == 1 ? "1 terminal" : "\(count) terminals" }
            let what = switch status {
            case "error": "with an error"
            case "unknown": "with an unknown status"
            default: status
            }
            return (count == 1 ? "1 agent " : "\(count) agents ") + what
        }
    }

    /// The order of the icons: what needs you first.
    static let statuses = ["waiting", "error", "busy", "starting", "done", "paused", "finished", "unknown"]

    /// An icon for each status an agent has, then the terminals.
    static func items(_ sessions: [Session]) -> [Item] {
        let counts = Dictionary(sessions.filter { !$0.isArchived }.map { (Kind($0), 1) }, uniquingKeysWith: +)
        return (statuses.map(Kind.agents) + [.terminals]).compactMap { kind in counts[kind].map { Item(kind: kind, count: $0) } }
    }

    /// The next session an icon counts, down the list from the selected one and
    /// round to the first.
    static func next(_ kind: Kind, in sessions: [Session], after selected: String?) -> String? {
        let from = sessions.firstIndex { $0.id == selected }.map { $0 + 1 } ?? 0
        return (sessions[from...] + sessions[..<from]).first { !$0.isArchived && Kind($0) == kind }?.id
    }
}

/// How the sidebar fills its side of the window, kept for next time.
nonisolated struct SidebarSize: Codable, Equatable {
    static let key = "sidebarSize"
    /// The narrowest and widest it can be, open.
    static let widths: ClosedRange<Double> = 200...360
    /// Its width open, before you give it one.
    static let start: Double = 260
    /// Its width collapsed.
    static let strip: Double = 48

    var collapsed = false
    /// The width you gave it, open; nil before you did.
    var width: Double?

    static func load(_ defaults: UserDefaults = .standard) -> SidebarSize {
        guard let data = defaults.data(forKey: key), var saved = try? JSONDecoder().decode(SidebarSize.self, from: data) else {
            return SidebarSize()
        }
        saved.width = saved.width.map { min(max($0, widths.lowerBound), widths.upperBound) }
        return saved
    }

    func save(_ defaults: UserDefaults = .standard) {
        if let data = try? JSONEncoder().encode(self) { defaults.set(data, forKey: Self.key) }
    }
}
