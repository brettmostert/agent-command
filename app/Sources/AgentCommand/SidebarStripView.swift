import SwiftUI

/// Any agent: a robot's head, in the style of the agents' own marks.
nonisolated struct AnyAgentMarkShape: PixelMark {
    static let pixels = [
        "       ##       ",
        "   ##########   ",
        "  ############  ",
        "####  ####  ####",
        "####  ####  ####",
        "  ############  ",
        "   ##########   ",
    ]
}

/// The sidebar collapsed to a strip: an icon with a count for each status your
/// agents have, and one for your terminals.
struct SidebarStripView: View {
    let store: SessionStore
    let expand: () -> Void
    /// Shows the next session an icon counts.
    let showNext: (SidebarStrip.Kind) -> Void
    private var theme: AppTheme { .shared }

    var body: some View {
        VStack(spacing: 4) {
            SidebarToggle(collapsed: true, toggle: expand).padding(.bottom, 6)
            ScrollView(showsIndicators: false) {
                VStack(spacing: 4) {
                    ForEach(SidebarStrip.items(store.stripSessions)) { item in
                        Button { showNext(item.kind) } label: { icon(item) }
                            .buttonStyle(.plain)
                            .help(item.title + ". Click to show the next one.")
                            .accessibilityLabel(item.title)
                    }
                }
            }
            if let problem = store.problem {
                Button(action: expand) { Image(systemName: "exclamationmark.triangle").foregroundStyle(theme.red) }
                    .buttonStyle(.plain)
                    .help(problem)
                    .accessibilityLabel(problem)
                    .padding(.bottom, 8)
            }
        }
        .padding(.top, 4)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .top)
    }

    private func icon(_ item: SidebarStrip.Item) -> some View {
        VStack(spacing: 2) {
            switch item.kind {
            case .agents: AnyAgentMarkShape().fill(color(item.kind)).frame(width: 20, height: 17)
            case .terminals: Image(systemName: "terminal").font(.system(size: 15)).foregroundStyle(color(item.kind)).frame(height: 17)
            }
            HStack(spacing: 3) {
                if !item.mark.isEmpty { Text(item.mark).foregroundStyle(color(item.kind)) }
                Text("\(item.count)").foregroundStyle(theme.fg)
            }
            .font(AppFont.ui(11))
        }
        .frame(width: 40, height: 40)
        .contentShape(Rectangle())
    }

    private func color(_ kind: SidebarStrip.Kind) -> Color {
        switch kind {
        case .agents(let status): theme.status(status)
        case .terminals: theme.fg
        }
    }
}

/// The button that collapses the sidebar, and expands it.
struct SidebarToggle: View {
    let collapsed: Bool
    let toggle: () -> Void

    var body: some View {
        let title = collapsed ? "Expand the sidebar" : "Collapse the sidebar"
        let key = Keymap.shared.label(.toggleSidebar)
        Button(action: toggle) {
            Image(systemName: "sidebar.left").foregroundStyle(AppTheme.shared.dim).frame(width: 22, height: 20).contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .help(key.isEmpty ? title : "\(title) (\(key))")
        .accessibilityLabel(title)
    }
}
