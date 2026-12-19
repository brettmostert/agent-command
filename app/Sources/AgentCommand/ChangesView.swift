import AppKit
import SwiftUI

/// What the changes panel does outside itself.
struct ChangesActions {
    var explain: (Session, ExplainRequest) -> Void
    var close: () -> Void
    /// Gives the keyboard back to the terminal.
    var leave: () -> Void
    var isVisible: () -> Bool
}

/// The panel beside the panes: what changed in the focused session's folder.
struct ChangesPanel: View {
    let store: SessionStore
    let state: ChangesPanelState
    let actions: ChangesActions

    private var theme: AppTheme { .shared }

    var body: some View {
        Group {
            if !state.isOpen {
                Color.clear // closed, it reads nothing
            } else if let session = store.selectedID.flatMap(store.session(id:)), session.can(.diff) {
                ChangesView(session: session, state: state, actions: actions).id(session.id)
            } else {
                VStack(alignment: .leading, spacing: 0) {
                    ChangesBar(summary: "", close: actions.close)
                    Text(whyNot).foregroundStyle(theme.dim).padding(10)
                    Spacer(minLength: 0)
                }
            }
        }
        .font(AppFont.ui(12))
        .foregroundStyle(theme.fg)
        .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
        .background(theme.bg)
    }

    private var whyNot: String {
        guard let session = store.selectedID.flatMap(store.session(id:)) else { return "No session to show the changes of." }
        if session.isOnHost {
            return "The acmd on \(session.hostName) is too old to show a session's changes, or isn't connected."
        }
        return "This session has no folder to show the changes of."
    }
}

/// The panel's top line: the branch, worktree switcher (when there is more than one), and close.
private struct ChangesBar: View {
    let summary: String
    var worktrees: [DiffWorktree] = []
    var activeRoot = ""
    var chooseWorktree: ((String?) -> Void)?
    let close: () -> Void

    var body: some View {
        let theme = AppTheme.shared
        HStack(spacing: 10) {
            Text("Changes").fontWeight(.bold).fixedSize()
            if worktrees.count > 1, let chooseWorktree {
                Menu {
                    ForEach(worktrees) { wt in
                        Button {
                            chooseWorktree(wt.current ? nil : wt.path)
                        } label: {
                            if wt.path == activeRoot {
                                Label(wt.label, systemImage: "checkmark")
                            } else {
                                Text(wt.label)
                            }
                        }
                    }
                } label: {
                    HStack(spacing: 3) {
                        Text(summary).lineLimit(1).truncationMode(.middle)
                        Text("▾")
                    }
                    .foregroundStyle(theme.dim)
                }
                .menuStyle(.borderlessButton)
                .fixedSize(horizontal: false, vertical: true)
                .help("Switch git worktree (\(activeRoot))")
                .accessibilityLabel("Worktree: \(summary)")
            } else {
                Text(summary).foregroundStyle(theme.dim).lineLimit(1).truncationMode(.middle).help(summary)
            }
            Spacer(minLength: 0)
            Button("✕", action: close).foregroundStyle(theme.dim).accessibilityLabel("Close changes")
        }
        .buttonStyle(.plain)
        .font(AppFont.ui(11))
        .padding(.horizontal, 10)
        .frame(height: 24)
        .overlay(alignment: .bottom) { Rectangle().fill(Color(nsColor: theme.line)).frame(height: 1) }
    }
}

private struct ChangesView: View {
    let session: Session
    let state: ChangesPanelState
    let actions: ChangesActions
    @State private var model: ChangesModel
    /// The file list's height as a drag of its edge started.
    @State private var dragFrom: Double?
    @FocusState private var listFocused: Bool

    init(session: Session, state: ChangesPanelState, actions: ChangesActions) {
        self.session = session
        self.state = state
        self.actions = actions
        _model = State(initialValue: ChangesModel(session: session.target, folders: state.folders, isVisible: actions.isVisible) {
            try await DaemonClient.shared.call("session.diff", $0)
        })
    }

    private var theme: AppTheme { .shared }
    private var asks: Bool { session.can(.explain) }

    private func explain(_ path: String, _ lines: [DiffLine]? = nil) {
        actions.explain(session, model.explaining(path, lines))
    }

    var body: some View {
        GeometryReader { space in
            VStack(alignment: .leading, spacing: 0) {
                ChangesBar(
                    summary: model.diff?.summary ?? "",
                    worktrees: model.diff?.worktrees ?? [],
                    activeRoot: model.diff?.root ?? "",
                    chooseWorktree: { next in Task { await model.setWorktree(next) } },
                    close: actions.close
                )
                if let problem = model.problem { note(problem) }
                if let diff = model.diff {
                    if diff.files.isEmpty {
                        note("Nothing has changed\(diff.since).")
                    } else {
                        totals(diff)
                        files(diff).frame(height: min(state.filesHeight, max(space.size.height - 160, 60)))
                        edge(limit: space.size.height - 160)
                        if let file = model.file { self.file(file) }
                    }
                } else if model.problem == nil {
                    note("Reading the changes…")
                }
                Spacer(minLength: 0)
            }
        }
        .onAppear { model.start() }
        .onDisappear { model.stop() }
    }

    private func note(_ text: String) -> some View {
        Text(text).foregroundStyle(theme.dim).textSelection(.enabled).padding(10)
    }

    private func totals(_ diff: SessionDiff) -> some View {
        let uncommitted = diff.files.count(where: \.uncommitted)
        return HStack(spacing: 8) {
            Text(verbatim: "\(diff.files.count)\(diff.truncated ? "+" : "") \(diff.files.count == 1 ? "file" : "files")").foregroundStyle(theme.dim)
            Text(verbatim: "+\(diff.files.reduce(0) { $0 + $1.added })").foregroundStyle(theme.green)
            Text(verbatim: "−\(diff.files.reduce(0) { $0 + $1.removed })").foregroundStyle(theme.red)
            if uncommitted > 0 {
                HStack(spacing: 4) {
                    Text("●").foregroundStyle(theme.yellow)
                    Text(verbatim: "\(uncommitted) uncommitted").foregroundStyle(theme.dim)
                }
                .help("Files with changes that aren't committed yet: ● here, and a bar beside each line")
                .accessibilityElement(children: .combine)
            }
            Spacer(minLength: 0)
            viewButton("Flat", folders: false, help: "List the files by their paths")
            viewButton("Folders", folders: true, help: "List the files in their folders")
        }
        .lineLimit(1)
        .font(AppFont.ui(11))
        .padding(.horizontal, 10)
        .padding(.vertical, 4)
    }

    private func viewButton(_ title: String, folders: Bool, help: String) -> some View {
        Button(title) {
            state.folders = folders
            model.setFolders(folders)
            listFocused = true // so the arrows go through them
        }
        .buttonStyle(.plain)
        .foregroundStyle(model.folders == folders ? theme.yellow : theme.dim)
        .help(help)
        .accessibilityAddTraits(model.folders == folders ? .isSelected : [])
        .fixedSize()
    }

    private func files(_ diff: SessionDiff) -> some View {
        ScrollViewReader { proxy in
            ScrollView {
                LazyVStack(alignment: .leading, spacing: 0) {
                    ForEach(model.rows) { row($0) }
                    if diff.truncated { note("There are more files than these.") }
                }
            }
            .onChange(of: model.folder + model.path) { proxy.scrollTo(model.folder.isEmpty ? model.path : model.folder) }
        }
        .focusable()
        .focusEffectDisabled()
        .focused($listFocused)
        .onKeyPress(.downArrow) { step(1) }
        .onKeyPress(.upArrow) { step(-1) }
        .onKeyPress(.leftArrow) { run { await $0.left() } }
        .onKeyPress(.rightArrow) { run { await $0.right() } }
        .onKeyPress("h") { run { await $0.left() } }
        .onKeyPress("l") { run { await $0.right() } }
        .onKeyPress("j") { step(1) }
        .onKeyPress("k") { step(-1) }
        .onKeyPress(.escape) {
            actions.leave()
            return .handled
        }
        .accessibilityLabel("Changed files")
    }

    private func step(_ by: Int) -> KeyPress.Result { run { await $0.step(by) } }

    private func run(_ work: @escaping (ChangesModel) async -> Void) -> KeyPress.Result {
        Task { await work(model) }
        return .handled
    }

    @ViewBuilder private func row(_ row: ChangesRow) -> some View {
        if let file = row.file { fileRow(file, row) } else { folderRow(row) }
    }

    private func dot(_ row: ChangesRow) -> some View {
        Text(row.uncommitted ? "●" : " ").foregroundStyle(theme.yellow).accessibilityLabel(row.uncommitted ? "Not committed" : "")
            .padding(.trailing, Double(min(row.depth, 8)) * 12)
    }

    private func folderRow(_ row: ChangesRow) -> some View {
        HStack(spacing: 6) {
            dot(row)
            Text(row.closed ? "▸" : "▾").foregroundStyle(theme.dim)
            Text(row.name).lineLimit(1).truncationMode(.middle)
            Spacer(minLength: 4)
        }
        .padding(.horizontal, 10)
        .frame(height: 20)
        .background(model.isAt(row) ? theme.fg.opacity(listFocused ? 0.2 : 0.12) : .clear)
        .contentShape(Rectangle())
        .onTapGesture {
            listFocused = true
            model.fold(row.folder, closed: !row.closed)
        }
        .contextMenu { Button("Copy Path") { Clipboard.copy(row.folder) } }
        .help(row.folder)
        .accessibilityElement(children: .combine)
        .accessibilityLabel("Folder \(row.name), \(row.closed ? "closed" : "open")\(row.uncommitted ? ", with changes not committed" : "")")
        .accessibilityAddTraits(model.isAt(row) ? [.isButton, .isSelected] : .isButton)
        .id(row.id)
    }

    private func fileRow(_ file: ChangedFile, _ row: ChangesRow) -> some View {
        let chosen = model.isAt(row)
        let color = ["added": theme.green, "deleted": theme.red, "conflicted": theme.red][file.status] ?? theme.yellow
        return HStack(spacing: 6) {
            dot(row)
            Text(file.mark).foregroundStyle(color)
            Text(file.name).lineLimit(1).layoutPriority(1)
            Text(model.folders ? "" : file.folder).font(AppFont.ui(11)).foregroundStyle(theme.dim).lineLimit(1).truncationMode(.head)
            Spacer(minLength: 4)
            if file.binary {
                Text("binary").foregroundStyle(theme.dim).fixedSize()
            } else {
                if file.added > 0 { Text(verbatim: "+\(file.added)").foregroundStyle(theme.green).fixedSize() }
                if file.removed > 0 { Text(verbatim: "−\(file.removed)").foregroundStyle(theme.red).fixedSize() }
            }
        }
        .padding(.horizontal, 10)
        .frame(height: 20)
        .background(chosen ? theme.fg.opacity(listFocused ? 0.2 : 0.12) : .clear)
        .contentShape(Rectangle())
        .onTapGesture {
            listFocused = true
            Task { await model.choose(file.path) }
        }
        .contextMenu {
            Button("Explain File") { explain(file.path) }.disabled(!asks)
            Divider()
            Button("Copy Path") { Clipboard.copy(file.path) }
        }
        .help("\(file.path): \(file.statusText)\(file.uncommitted ? ", with changes not committed" : "")")
        .accessibilityElement(children: .combine)
        .accessibilityAddTraits(chosen ? [.isButton, .isSelected] : .isButton)
        .id(file.path)
    }

    /// The line under the file list, to drag.
    private func edge(limit: Double) -> some View {
        Rectangle().fill(Color(nsColor: theme.line)).frame(height: 1)
            .overlay {
                Color.clear.frame(height: 9).contentShape(Rectangle())
                    .pointerStyle(.rowResize)
                    .gesture(DragGesture(minimumDistance: 1, coordinateSpace: .global)
                        .onChanged { drag in
                            let from = dragFrom ?? state.filesHeight
                            dragFrom = from
                            state.filesHeight = min(max(from + drag.translation.height, 60), max(limit, 60))
                        }
                        .onEnded { _ in dragFrom = nil })
            }
            .zIndex(1)
    }

    @ViewBuilder private func file(_ file: ChangedFile) -> some View {
        HStack(spacing: 8) {
            Text(file.path).lineLimit(1).truncationMode(.head).help(file.path)
            Spacer(minLength: 4)
            if asks {
                Button("explain") { explain(file.path) }
                    .buttonStyle(.plain)
                    .foregroundStyle(theme.blue)
                    .help("Ask the session's agent to explain this file's changes")
            }
        }
        .font(AppFont.ui(11))
        .padding(.horizontal, 10)
        .frame(height: 24)
        .overlay(alignment: .bottom) { Rectangle().fill(Color(nsColor: theme.line)).frame(height: 1) }
        if let why = file.whyEmpty {
            note(why)
        } else {
            DiffTextArea(file: file, theme: theme, asks: asks, leave: actions.leave) { explain(file.path, $0) }
            if file.truncated { note("This diff is too large to show in full.") }
        }
    }
}

/// A file's diff as text you can select across lines, with a menu to ask
/// about it.
private struct DiffTextArea: NSViewRepresentable {
    let file: ChangedFile
    let theme: AppTheme
    let asks: Bool
    let leave: () -> Void
    /// Asks about lines; nil for the whole file.
    let explain: ([DiffLine]?) -> Void

    func makeNSView(context: Context) -> NSScrollView {
        let scroll = NSScrollView()
        scroll.hasVerticalScroller = true
        scroll.drawsBackground = false
        scroll.documentView = DiffTextView.make()
        return scroll
    }

    func updateNSView(_ scroll: NSScrollView, context: Context) {
        guard let view = scroll.documentView as? DiffTextView else { return }
        view.asks = asks
        view.leave = leave
        view.explain = explain
        view.show(file, theme: theme)
    }
}

/// The diff's text. The line numbers and the colors behind the lines are drawn,
/// not in the text, so what you copy is only the code.
final class DiffTextView: NSTextView {
    var asks = false
    var leave: () -> Void = {}
    var explain: ([DiffLine]?) -> Void = { _ in }
    private(set) var diff = DiffText(ChangedFile(path: ""))
    private var file: ChangedFile?
    private var background: NSColor?
    private var numbers: [NSAttributedString.Key: Any] = [:]
    private static let gutter: CGFloat = 84

    static func make() -> DiffTextView {
        // TextKit 1: the lines' places are asked for to draw behind them.
        let storage = NSTextStorage()
        let layout = NSLayoutManager()
        layout.allowsNonContiguousLayout = true
        let container = NSTextContainer(size: NSSize(width: 0, height: CGFloat.greatestFiniteMagnitude))
        container.widthTracksTextView = true
        container.lineFragmentPadding = 0
        storage.addLayoutManager(layout)
        layout.addTextContainer(container)
        let view = DiffTextView(frame: .zero, textContainer: container)
        view.isEditable = false
        view.isRichText = false
        view.drawsBackground = false
        view.isVerticallyResizable = true
        view.maxSize = NSSize(width: CGFloat.greatestFiniteMagnitude, height: CGFloat.greatestFiniteMagnitude)
        view.autoresizingMask = [.width]
        view.textContainerInset = NSSize(width: gutter / 2, height: 0)
        view.setAccessibilityLabel("Diff")
        return view
    }

    /// The text starts after the numbers, and runs to the view's edge.
    override var textContainerOrigin: NSPoint { NSPoint(x: Self.gutter, y: 0) }

    /// Shows a file's diff. The same one again changes nothing, and a newer one
    /// of the same file keeps how far it's scrolled.
    func show(_ next: ChangedFile, theme: AppTheme) {
        guard next != file || theme.background != background else { return }
        let top = next.path == file?.path ? enclosingScrollView?.contentView.bounds.origin : .zero
        file = next
        background = theme.background
        diff = DiffText(next)
        let style = NSMutableParagraphStyle()
        style.lineBreakMode = .byWordWrapping
        style.defaultTabInterval = 4 * AppFont.appKit(12).maximumAdvancement.width
        style.tabStops = []
        let text = NSMutableAttributedString(string: diff.text, attributes: [
            .font: AppFont.appKit(12), .foregroundColor: theme.foreground, .paragraphStyle: style,
        ])
        for row in diff.rows {
            if row.line == nil {
                text.addAttribute(.foregroundColor, value: theme.ansiColor(6), range: row.range)
            } else if row.line?.kind == "note" {
                text.addAttribute(.foregroundColor, value: NSColor(theme.dim), range: row.range)
            }
        }
        numbers = [.font: AppFont.appKit(11), .foregroundColor: NSColor(theme.dim)]
        selectedTextAttributes = [.backgroundColor: theme.foreground.withAlphaComponent(0.28)]
        textStorage?.setAttributedString(text)
        setSelectedRange(NSRange(location: 0, length: 0))
        if let top {
            layoutManager.map { $0.ensureLayout(for: textContainer!) }
            scroll(top)
        }
        needsDisplay = true
    }

    override func drawBackground(in rect: NSRect) {
        super.drawBackground(in: rect)
        guard let layoutManager, let textContainer, !diff.rows.isEmpty else { return }
        let theme = AppTheme.shared
        let glyphs = layoutManager.glyphRange(
            forBoundingRect: rect.offsetBy(dx: -Self.gutter, dy: 0).union(NSRect(x: 0, y: rect.minY, width: 1, height: rect.height)), in: textContainer)
        layoutManager.enumerateLineFragments(forGlyphRange: glyphs) { [self] fragment, _, _, range, _ in
            let start = layoutManager.characterIndexForGlyph(at: range.location)
            guard let at = diff.row(at: start) else { return }
            let row = diff.rows[at]
            let band = NSRect(x: 0, y: fragment.minY, width: bounds.width, height: fragment.height)
            switch row.line?.kind {
            case "add": fill(theme.ansiColor(2), 0.16, band)
            case "delete": fill(theme.ansiColor(1), 0.16, band)
            case nil: fill(theme.foreground, 0.06, band)
            default: break
            }
            if row.line?.uncommitted == true {
                theme.ansiColor(3).setFill()
                NSRect(x: 0, y: band.minY, width: 3, height: band.height).fill()
            }
            guard let line = row.line, start == row.range.location else { return } // its first line only, when it wraps
            for (number, right) in [(line.old, 34.0), (line.new, 66.0)] {
                guard let number else { continue }
                let label = NSAttributedString(string: String(number), attributes: numbers)
                label.draw(at: NSPoint(x: right - label.size().width, y: fragment.minY + 1))
            }
            if let sign = ["add": "+", "delete": "−", "note": "\\"][line.kind] {
                NSAttributedString(string: sign, attributes: numbers).draw(at: NSPoint(x: 72, y: fragment.minY + 1))
            }
        }
    }

    private func fill(_ color: NSColor, _ alpha: CGFloat, _ band: NSRect) {
        color.withAlphaComponent(alpha).setFill()
        band.fill(using: .sourceOver)
    }

    override func cancelOperation(_ sender: Any?) { leave() }

    override func menu(for event: NSEvent) -> NSMenu? {
        menu(at: characterIndexForInsertion(at: convert(event.locationInWindow, from: nil)))
    }

    /// The menu for a right click at a place in the text: the selection when
    /// there is one, the block there, and the file.
    func menu(at index: Int) -> NSMenu {
        let menu = NSMenu()
        menu.autoenablesItems = false
        func add(_ title: String, enabled: Bool = true, _ run: @escaping () -> Void) {
            let action = MenuAction(run)
            let item = NSMenuItem(title: title, action: #selector(MenuAction.fire), keyEquivalent: "")
            item.target = action
            item.representedObject = action
            item.isEnabled = enabled
            menu.addItem(item)
        }
        let picked = diff.lines(in: selectedRange())
        if !picked.isEmpty {
            add(picked.count == 1 ? "Explain Selected Line" : "Explain Selected Lines", enabled: asks) { [weak self] in self?.explain(picked) }
        }
        let block = diff.block(at: index)
        if !block.isEmpty {
            add("Explain This Block", enabled: asks) { [weak self] in self?.explain(block) }
        }
        add("Explain File", enabled: asks) { [weak self] in self?.explain(nil) }
        menu.addItem(.separator())
        if selectedRange().length > 0 {
            add("Copy") { [weak self] in self?.copy(nil) }
        }
        add("Copy Path") { [weak self] in Clipboard.copy(self?.file?.path ?? "") }
        return menu
    }
}

/// What a menu item runs: the item keeps it, as its represented object.
final class MenuAction: NSObject {
    private let run: () -> Void

    init(_ run: @escaping () -> Void) { self.run = run }

    @objc func fire() { run() }
}
