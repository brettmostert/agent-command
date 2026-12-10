import SwiftUI

/// Which session to take over from: those whose agent has a transcript, on
/// one host when the taker is a session you have, newest first. A search
/// narrows them by name, id or folder.
struct TakeOverChoice {
    let sessions: [Session]
    private(set) var search = ""
    private(set) var selected = 0

    /// excluding is the taker, which can't take over from itself; host, when
    /// given, is the only one listed from ("" this Mac).
    @MainActor init(_ all: [Session], excluding: String? = nil, host: String? = nil) {
        sessions = all
            .filter { $0.canBeTakenOver && $0.id != excluding && (host == nil || $0.hostName == host) }
            .sorted { ($0.lastActive ?? .distantPast) > ($1.lastActive ?? .distantPast) }
    }

    var matches: [Session] {
        let query = search.trimmingCharacters(in: .whitespaces).lowercased()
        guard !query.isEmpty else { return sessions }
        let ranked = sessions.enumerated().compactMap { index, s in s.resumeRank(query).map { (rank: $0, index: index, session: s) } }
        return ranked.sorted { ($0.rank, $0.index) < ($1.rank, $1.index) }.map(\.session)
    }

    /// What return picks.
    var chosen: Session? {
        let list = matches
        return list.indices.contains(selected) ? list[selected] : nil
    }

    mutating func setSearch(_ text: String) {
        search = text
        selected = 0
    }

    mutating func move(_ delta: Int) {
        let count = matches.count
        if count > 0 { selected = (selected + delta + count) % count }
    }
}

/// Asks which session to take over from.
struct TakeOverView: View {
    let title: String
    let close: () -> Void
    let choose: (Session) -> Void
    @State var choice: TakeOverChoice

    private var theme: AppTheme { .shared }

    var body: some View {
        let list = choice.matches
        PopupBox(
            title: title,
            placeholder: "Search by name, id or folder",
            search: Binding(get: { choice.search }, set: { choice.setSearch($0) }),
            close: close,
            onMove: { choice.move($0) },
            onSubmit: {
                if let session = choice.chosen { choose(session) }
            }
        ) {
            ScrollViewReader { proxy in
                ScrollView {
                    VStack(alignment: .leading, spacing: 0) {
                        if list.isEmpty {
                            Text(choice.sessions.isEmpty ? "No session has a transcript to take over from yet" : "No matching sessions")
                                .foregroundStyle(theme.dim)
                                .padding(.horizontal, 24)
                        }
                        ForEach(list) { session in
                            ResumeRow(session: session, isSelected: session.id == choice.chosen?.id)
                                .id(session.id)
                                .contentShape(Rectangle())
                                .onTapGesture { choose(session) }
                        }
                    }
                }
                .frame(maxHeight: 520)
                .fixedSize(horizontal: false, vertical: true)
                .onChange(of: choice.chosen?.id) {
                    if let id = choice.chosen?.id { proxy.scrollTo(id) }
                }
            }
        }
    }
}
