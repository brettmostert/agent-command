import SwiftUI

/// A session's transcript, in its own window: your prompts, the agent's
/// replies, and a line for each tool, which opens to show what it was given
/// and what it returned. It opens at the newest entry, and keeps to the end
/// as the session runs unless you've scrolled up.
struct TranscriptView: View {
    @Bindable var model: TranscriptModel
    /// Opens a sub-agent's transcript in its own window.
    var openSubagent: (Subagent) -> Void = { _ in }

    @State private var atEnd = true
    @State private var top: Int?
    /// The blocks shown whole, by their tool's seq and which block.
    @State private var whole: Set<String> = []
    /// The list of sub-agents at the top is open.
    @State private var listOpen = false

    /// A block longer than this shows its first lines, and a button for the rest.
    static let shownLines = 40

    private var theme: AppTheme { .shared }

    var body: some View {
        ScrollViewReader { proxy in
            VStack(alignment: .leading, spacing: 0) {
                header { proxy.scrollTo(Self.endID, anchor: .bottom) }
                Rectangle().fill(Color(nsColor: theme.line)).frame(height: 1)
                if !model.subagents.isEmpty {
                    subagentList
                    Rectangle().fill(Color(nsColor: theme.line)).frame(height: 1)
                }
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 10) {
                        if !model.older.isEmpty {
                            Text("Loading earlier entries…")
                                .foregroundStyle(theme.dim)
                                .onAppear { Task { await model.loadOlder() } }
                        }
                        ForEach(lines) { line in
                            self.line(line).id(line.id)
                        }
                        if model.loaded && model.rows.isEmpty {
                            Text("Nothing yet: the agent hasn't started a conversation.").foregroundStyle(theme.dim)
                        }
                        Color.clear.frame(height: 1).id(Self.endID)
                    }
                    .scrollTargetLayout()
                    .padding(16)
                }
                .scrollPosition(id: $top, anchor: .top)
                .defaultScrollAnchor(.bottom, for: .initialOffset)
                .onScrollGeometryChange(for: Bool.self) { g in
                    g.contentOffset.y + g.containerSize.height >= g.contentSize.height - 40
                } action: { _, end in
                    atEnd = end
                }
                .onChange(of: model.grew) {
                    if atEnd { proxy.scrollTo(Self.endID, anchor: .bottom) }
                }
            }
        }
        .font(AppFont.ui(13))
        .foregroundStyle(theme.fg)
        .background(theme.bg)
        .frame(minWidth: 420, minHeight: 300)
    }

    private static let endID = -1

    /// The session's sub-agents, at the top: a line with how many, which opens
    /// to list them. Each opens its own window.
    private var subagentList: some View {
        ScrollView {
            SubagentRows(agents: model.subagents, inset: 16, showsType: true, open: $listOpen, select: openSubagent)
        }
        .frame(maxHeight: listOpen ? 180 : 20)
        .fixedSize(horizontal: false, vertical: true)
        .padding(.vertical, 6)
    }

    private func header(jump: @escaping () -> Void) -> some View {
        HStack(spacing: 10) {
            Text(model.title).fontWeight(.bold).foregroundStyle(theme.yellow).lineLimit(1)
            if !model.session.host.isNilOrEmpty {
                Text("on \(model.session.host ?? "")").font(AppFont.ui(11)).foregroundStyle(theme.dim)
            }
            Spacer()
            if let problem = model.problem {
                Text(problem).font(AppFont.ui(11)).foregroundStyle(theme.red).lineLimit(2).help(problem)
            } else if !atEnd {
                Button("Jump to the end", action: jump)
                    .buttonStyle(.plain)
                    .font(AppFont.ui(11))
                    .foregroundStyle(theme.cyan)
            }
        }
        .padding(.horizontal, 16)
        .frame(height: 34)
    }

    /// One thing in the list: a turn's prompt, the line for its tools, a tool
    /// when that line is open, or a reply or note. Each is the list's own
    /// child, so scrolling keeps its place by it.
    enum Line: Identifiable {
        case group(TranscriptModel.Turn)
        case row(TranscriptModel.Row)

        var id: Int {
            switch self {
            case .group(let turn): -2 - turn.id // apart from the seqs, and the end's -1
            case .row(let row): row.id
            }
        }
    }

    private var lines: [Line] {
        model.turns.flatMap { turn -> [Line] in
            var out: [Line] = []
            if let prompt = turn.prompt { out.append(.row(TranscriptModel.Row(entry: prompt))) }
            if !turn.tools.isEmpty {
                out.append(.group(turn))
                if model.openTurns.contains(turn.id) { out += turn.tools.map(Line.row) }
            }
            return out + turn.said.map(Line.row)
        }
    }

    @ViewBuilder private func line(_ line: Line) -> some View {
        switch line {
        case .group(let turn): toolGroup(turn)
        case .row(let row): self.row(row)
        }
    }

    /// A turn's tools on one line: how many, and how many failed or haven't
    /// finished. It opens to list them.
    private func toolGroup(_ turn: TranscriptModel.Turn) -> some View {
        let open = model.openTurns.contains(turn.id)
        return Button { model.toggle(turn) } label: {
            HStack(spacing: 6) {
                Text(open ? "▾" : "▸").foregroundStyle(theme.dim).frame(width: 10)
                Text(turn.tools.count == 1 ? "1 tool" : "\(turn.tools.count) tools").foregroundStyle(theme.magenta)
                if turn.failed > 0 { Text("· \(turn.failed) failed").foregroundStyle(theme.red) }
                if let took = turn.toolTime {
                    Text("· \(TranscriptTime.span(took))").foregroundStyle(theme.dim).help("How long its tools ran")
                }
                // Only the last turn can still be running: an earlier tool with
                // no result was interrupted.
                if turn.running > 0 && turn.id == model.turns.last?.id {
                    Text("· \(turn.running) running").foregroundStyle(theme.dim)
                }
                Spacer(minLength: 0)
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .padding(.leading, 12)
        .help(open ? "Hide the tools it ran" : "Show the tools it ran")
    }

    @ViewBuilder private func row(_ row: TranscriptModel.Row) -> some View {
        let e = row.entry
        switch e.kind {
        case "prompt":
            message("You", color: theme.cyan, at: e.time) {
                Text(e.text).textSelection(.enabled).fixedSize(horizontal: false, vertical: true)
            }
            .padding(.top, 8)
            cutNote(e)
        case "reply":
            message(model.agent, color: theme.yellow, at: e.time) {
                MarkdownView(e.text, dim: theme.dim, panel: Color(nsColor: theme.line), code: theme.yellow)
            }
            cutNote(e)
        case "tool":
            tool(row)
        default: // a note
            Text("— \(e.text)").foregroundStyle(theme.dim).textSelection(.enabled)
                .help(e.time.map { TranscriptTime.full($0) } ?? "")
        }
    }

    private func message(_ who: String, color: Color, at time: Date?, @ViewBuilder _ content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Text(who).fontWeight(.bold).foregroundStyle(color)
                if let time {
                    Text(TranscriptTime.stamp(time)).font(AppFont.ui(11)).foregroundStyle(theme.dim)
                        .help(TranscriptTime.full(time))
                }
            }
            content()
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }

    private func tool(_ row: TranscriptModel.Row) -> some View {
        let e = row.entry, open = model.expanded.contains(row.id)
        return VStack(alignment: .leading, spacing: 6) {
            Button { model.toggle(row) } label: {
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    Text(open ? "▾" : "▸").foregroundStyle(theme.dim).frame(width: 10)
                    Text(e.tool).foregroundStyle(theme.magenta)
                    Text(e.summary).foregroundStyle(theme.dim).lineLimit(1).truncationMode(.tail)
                    Spacer(minLength: 0)
                    if let agent = model.subagent(of: row) {
                        Button("Open sub-agent") { openSubagent(agent) }
                            .buttonStyle(.plain)
                            .foregroundStyle(theme.cyan)
                            .help(agent.title)
                    }
                    if row.result == nil {
                        Text("…").foregroundStyle(theme.dim).help("Running, or its result is further down")
                    } else if row.result?.error == true {
                        Text("✗").foregroundStyle(theme.red).help("It failed")
                    }
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            if open {
                if let started = e.time {
                    let took = row.result?.time.map { TranscriptTime.span($0.timeIntervalSince(started)) }
                    Text("Ran at \(TranscriptTime.full(started))" + (took.map { ", took \($0)" } ?? ""))
                        .font(AppFont.ui(11)).foregroundStyle(theme.dim)
                        .padding(.leading, 16)
                }
                if !e.input.isEmpty { block("Input", e.input, key: "\(row.id)-in", cut: e.cut) }
                if let result = row.result {
                    block(result.error ? "Failed" : "Result", result.text.isEmpty ? "(nothing)" : result.text,
                          key: "\(row.id)-out", cut: result.cut, color: result.error ? theme.red : theme.dim)
                }
            }
        }
        .padding(.leading, 28) // under its turn's line
    }

    private func block(_ label: String, _ text: String, key: String, cut: Bool, color: Color? = nil) -> some View {
        let lines = text.split(separator: "\n", omittingEmptySubsequences: false)
        let long = lines.count > Self.shownLines && !whole.contains(key)
        return VStack(alignment: .leading, spacing: 4) {
            Text(label).font(AppFont.ui(11)).foregroundStyle(color ?? theme.dim)
            Text(long ? lines.prefix(Self.shownLines).joined(separator: "\n") : text)
                .font(AppFont.ui(12))
                .textSelection(.enabled)
                .fixedSize(horizontal: false, vertical: true)
                .padding(8)
                .frame(maxWidth: .infinity, alignment: .leading)
                .background(Color(nsColor: theme.line))
                .clipShape(RoundedRectangle(cornerRadius: 4))
            if long {
                Button("Show all \(lines.count) lines") { whole.insert(key) }
                    .buttonStyle(.plain)
                    .font(AppFont.ui(11))
                    .foregroundStyle(theme.cyan)
            }
            if cut { Text("Cut: it was longer.").font(AppFont.ui(11)).foregroundStyle(theme.dim) }
        }
        .padding(.leading, 16)
    }

    @ViewBuilder private func cutNote(_ e: TranscriptEntry) -> some View {
        if e.cut { Text("Cut: it was longer.").font(AppFont.ui(11)).foregroundStyle(theme.dim) }
    }
}

private extension Optional where Wrapped == String {
    var isNilOrEmpty: Bool { self?.isEmpty ?? true }
}

/// A sub-agent on one line: whether it runs, what it was asked, and its type.
struct SubagentLabel: View {
    let agent: Subagent
    var showsType = true
    var selected = false

    private var theme: AppTheme { .shared }

    var body: some View {
        HStack(spacing: 6) {
            Text(mark).foregroundStyle(selected ? theme.bg : color).frame(width: 10)
                .help(agent.status.isEmpty ? "" : agent.status.capitalized)
            Text(agent.title).foregroundStyle(selected ? theme.bg : theme.fg).lineLimit(1).truncationMode(.tail)
            if showsType && !agent.type.isEmpty {
                Text(agent.type).font(AppFont.ui(11)).foregroundStyle(selected ? theme.bg : theme.dim).lineLimit(1)
            }
            Spacer(minLength: 0)
        }
        .contentShape(Rectangle())
    }

    /// Running, done, or stopped (or a status from a newer acmd).
    private var mark: String {
        switch agent.status {
        case "running": "●"
        case "done": "✓"
        case "stopped": "■"
        default: "·"
        }
    }

    private var color: Color {
        switch agent.status {
        case "running": theme.yellow
        case "done": theme.green
        default: theme.dim
        }
    }
}
