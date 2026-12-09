import AppKit
import SwiftUI

/// The New Fan-out form: one prompt run in several harnesses, a session
/// each, from one folder, each in its own worktree when the folder is in a
/// git repo. Fan Out to Another Harness… opens it with only the rows.
struct FanOutFormView: View {
    let close: () -> Void
    /// Asks for a folder, starting at the path given, and hands it back.
    let choosePath: (String?, String, @escaping (String) -> Void) -> Void
    /// Starts it; done gets why nothing started, or nil once it's started.
    let start: (FanOutDraft, Bool, @escaping (String?) -> Void) -> Void

    @State private var draft: FanOutDraft
    @State private var inRepo = false
    @State private var tried = false
    @State private var starting = false
    @State private var error: String?
    @State private var open: Set<UUID> = []
    private var list: HarnessList { .shared }
    private var theme: AppTheme { .shared }

    init(draft: FanOutDraft, close: @escaping () -> Void, choosePath: @escaping (String?, String, @escaping (String) -> Void) -> Void,
         start: @escaping (FanOutDraft, Bool, @escaping (String?) -> Void) -> Void) {
        (self.close, self.choosePath, self.start) = (close, choosePath, start)
        _draft = State(initialValue: draft)
        _inRepo = State(initialValue: FanOutDraft.inGitRepo(draft.folder))
    }

    private var title: String {
        if case .add(_, let name, _) = draft.mode { return "Fan out \(name) to another harness" }
        if draft.isFromSessions { return "Fan out \(draft.memberIDs.count) sessions" }
        return "New fan-out"
    }

    var body: some View {
        ZStack {
            theme.backdrop.ignoresSafeArea().onTapGesture(perform: close)
            VStack(alignment: .leading, spacing: 0) {
                HStack {
                    Text(title).fontWeight(.bold).foregroundStyle(theme.yellow)
                    Spacer()
                    Button("Cancel", action: close).keyboardShortcut(.cancelAction)
                    Button(starting ? "Starting…" : "Start", action: go)
                        .keyboardShortcut(.return, modifiers: .command)
                        .disabled(starting)
                        .help(draft.isFromSessions ? "Send the prompt to each session (⌘↩)" : "Start a session in each harness (⌘↩)")
                }
                .padding(.horizontal, 20).padding(.vertical, 14)
                Rectangle().fill(Color(nsColor: theme.line)).frame(height: 1)
                ScrollView {
                    VStack(alignment: .leading, spacing: 14) {
                        if draft.isFromSessions {
                            promptAndName
                            memberRows
                        } else {
                            if draft.isNew { newFields } else { promptShown }
                            harnessRows
                        }
                        if let problem = (tried ? draft.problem(inRepo: inRepo) : nil) ?? error {
                            Label(problem, systemImage: "exclamationmark.triangle.fill").font(AppFont.ui(11)).foregroundStyle(theme.red)
                                .fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    .padding(20)
                }
            }
            .frame(width: 680)
            .frame(maxHeight: 760)
            .fixedSize(horizontal: false, vertical: true)
            .background(theme.bg)
            .overlay { Rectangle().strokeBorder(Color(nsColor: theme.line), lineWidth: 1) }
        }
        .font(AppFont.ui(13))
        .foregroundStyle(theme.fg)
        .onExitCommand(perform: close)
        .onAppear { Set(draft.rows.map(\.harness.kind)).forEach { list.loadSettings(kind: $0) } }
        .onChange(of: draft.folder) { _, folder in inRepo = FanOutDraft.inGitRepo(folder) }
    }

    // MARK: A new fan-out's fields

    /// A fan-out of the marked sessions: its prompt and name.
    @ViewBuilder private var promptAndName: some View {
        field("Prompt") {
            MarkdownEditor(text: $draft.prompt, placeholder: "What should each session do? Markdown works: headings, lists, **bold**, `code`.")
                .frame(minHeight: 160)
                .overlay { outline(tried && draft.prompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty) }
        }
        field("Name", hint: "The sessions keep their names.") {
            TextField("", text: $draft.name, prompt: Text(draft.defaultName).foregroundStyle(theme.dim)).textFieldStyle(.plain)
                .padding(6).overlay { outline(false) }
        }
    }

    /// The marked sessions: each moves into the fan-out and is sent the prompt
    /// in its own folder, unless it can't take one now.
    private var memberRows: some View {
        field("Sessions", hint: "Each moves into the fan-out and gets the prompt in its own folder: typed in, or as it resumes.") {
            VStack(alignment: .leading, spacing: 6) {
                ForEach(draft.members) { m in
                    HStack(spacing: 8) {
                        Text(m.name).fontWeight(.bold).lineLimit(1)
                        Text(m.harness).foregroundStyle(theme.dim)
                        Spacer(minLength: 8)
                        if let why = m.leftOut {
                            Text("Left out: \(why)").foregroundStyle(theme.red).lineLimit(1)
                        } else {
                            Text(JobTime.tilde(m.folder)).foregroundStyle(theme.dim).lineLimit(1).truncationMode(.head)
                        }
                    }
                    .opacity(m.leftOut == nil ? 1 : 0.6)
                    .padding(6)
                    .overlay { outline(false) }
                }
            }
        }
    }

    @ViewBuilder private var newFields: some View {
        field("Prompt") {
            MarkdownEditor(text: $draft.prompt, placeholder: "What should each harness do? Markdown works: headings, lists, **bold**, `code`.")
                .frame(minHeight: 160)
                .overlay { outline(tried && draft.prompt.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty) }
        }
        field("Name", hint: "Its sessions are named after it, their harness and model: \(draft.firstSessionName).") {
            TextField("", text: $draft.name, prompt: Text(draft.defaultName).foregroundStyle(theme.dim)).textFieldStyle(.plain)
                .padding(6).overlay { outline(false) }
        }
        field("Folder", hint: "Where its sessions start.") {
            HStack {
                Text(draft.folder.isEmpty ? "None chosen" : JobTime.tilde(draft.folder))
                    .foregroundStyle(draft.folder.isEmpty ? theme.dim : theme.fg)
                    .lineLimit(1).truncationMode(.head)
                Spacer()
                Button("Choose…") { choosePath(draft.folder.nilIfEmpty, "Choose the folder its sessions start from") { draft.folder = $0 } }
            }
        }
        worktreeField
    }

    private var worktreeField: some View {
        field("Worktrees") {
            VStack(alignment: .leading, spacing: 8) {
                Toggle("Give each session its own git worktree, on its own branch", isOn: $draft.worktree).disabled(!inRepo)
                if !inRepo {
                    hint(draft.folder.isEmpty ? "Choose a folder in a git repo for worktrees." : "\(JobTime.tilde(draft.folder)) isn't in a git repo, so its sessions share it.")
                } else if draft.worktree {
                    HStack {
                        Picker("Where", selection: $draft.place) {
                            ForEach(WorktreePlace.allCases) { Text($0.label).tag($0) }
                        }
                        .fixedSize()
                        if draft.place == .folder {
                            Text(draft.placeFolder.isEmpty ? "None chosen" : JobTime.tilde(draft.placeFolder))
                                .foregroundStyle(draft.placeFolder.isEmpty ? theme.dim : theme.fg).lineLimit(1).truncationMode(.head)
                            Button("Choose…") { choosePath(draft.placeFolder.nilIfEmpty, "Choose the folder worktrees go in") { draft.placeFolder = $0 } }
                        }
                    }
                    let repo = FanOutDraft.repoRoot(draft.folder).map { URL(fileURLWithPath: $0).lastPathComponent } ?? "repo"
                    hint("Each goes in " + draft.place.example(folder: JobTime.tilde(draft.placeFolder), repo: repo) + ".")
                    Toggle("Save as the default for worktrees", isOn: $draft.savePlace)
                } else {
                    hint("Its sessions share the folder.")
                }
            }
        }
    }

    /// What Fan Out to Another Harness… runs: the fan-out's own prompt.
    private var promptShown: some View {
        field("Prompt", hint: draft.worktree ? "Each new session gets its own worktree, as the others did." : nil) {
            ScrollView {
                MarkdownView(draft.prompt, dim: theme.dim, panel: Color(nsColor: theme.line), code: theme.yellow)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(8)
            }
            .frame(maxHeight: 200)
            .overlay { outline(false) }
        }
    }

    // MARK: Harnesses

    private var harnessRows: some View {
        field("Harnesses", hint: "Each row is a session. A harness can run more than once, with other settings.") {
            VStack(alignment: .leading, spacing: 6) {
                ForEach($draft.rows) { $row in
                    rowView($row)
                }
                Menu("Add a Harness") {
                    ForEach(Harness.agents) { h in
                        Button(h.title) {
                            list.loadSettings(kind: h.kind)
                            draft.rows.append(FanOutRow(h))
                        }
                    }
                }
                .fixedSize()
            }
        }
    }

    private func rowView(_ row: Binding<FanOutRow>) -> some View {
        let r = row.wrappedValue
        let settings = list.settingsByKind[r.harness.kind] ?? []
        let isOpen = open.contains(r.id)
        return VStack(alignment: .leading, spacing: 8) {
            HStack(spacing: 8) {
                Picker("", selection: Binding(get: { row.wrappedValue.harness }, set: { h in
                    list.loadSettings(kind: h.kind)
                    row.wrappedValue.setHarness(h)
                })) {
                    ForEach(Harness.agents) { Text($0.title).tag($0) }
                }
                .labelsHidden().fixedSize()
                Text(r.summary(settings).isEmpty ? "\(r.harness.title)'s settings" : r.summary(settings))
                    .foregroundStyle(theme.dim).lineLimit(1)
                Spacer()
                Button(isOpen ? "Done" : "Settings…") {
                    if isOpen { open.remove(r.id) } else { open.insert(r.id) }
                }
                Button { draft.rows.removeAll { $0.id == r.id } } label: { Image(systemName: "minus.circle") }
                    .buttonStyle(.borderless).help("Remove this harness")
            }
            if isOpen {
                Grid(alignment: .leading, horizontalSpacing: 12, verticalSpacing: 8) {
                    ForEach(settings) { setting in
                        GridRow(alignment: .top) {
                            Text(setting.label).foregroundStyle(theme.dim).padding(.top, 4)
                            settingInput(setting, Binding(get: { row.wrappedValue.settings[setting.key] ?? "" },
                                                          set: { row.wrappedValue.settings[setting.key] = $0 }), harness: r.harness)
                        }
                    }
                }
                .padding(.leading, 8)
                Toggle("Save as \(r.harness.title)'s default for fan-outs", isOn: row.saveAsDefault).padding(.leading, 8)
            }
        }
        .padding(8)
        .overlay { outline(false) }
    }

    @ViewBuilder
    private func settingInput(_ setting: AgentSetting, _ value: Binding<String>, harness: Harness) -> some View {
        switch setting.kind {
        case "choice", "switch":
            Picker("", selection: value) {
                Text(SettingValues.inherited(setting, from: harness)).tag("")
                ForEach(setting.choices, id: \.self) { Text($0).tag($0) }
            }
            .labelsHidden().fixedSize()
        case "long", "list", "paths":
            VStack(alignment: .leading, spacing: 2) {
                TextEditor(text: value)
                    .font(.system(size: 12, design: .monospaced))
                    .scrollContentBackground(.hidden)
                    .frame(height: 44)
                    .overlay { outline(false) }
                hint("One a line. Empty: \(SettingValues.inherited(setting, from: harness)).")
            }
        default:
            let fallback = SettingValues.inherited(setting, from: harness)
            TextField("", text: value, prompt: Text(setting.choices.isEmpty ? fallback : fallback + ", or " + setting.choices.joined(separator: ", "))
                .foregroundStyle(theme.dim))
                .textFieldStyle(.plain)
                .padding(5).overlay { outline(false) }
        }
    }

    // MARK: Starting

    private func go() {
        tried = true
        error = nil
        guard draft.problem(inRepo: inRepo) == nil else { return }
        starting = true
        start(draft, inRepo) { failed in
            starting = false
            error = failed
        }
    }

    private func field(_ label: String, hint text: String? = nil, @ViewBuilder _ content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label).font(AppFont.ui(11)).foregroundStyle(theme.dim)
            content()
            if let text { hint(text) }
        }
    }

    private func hint(_ text: String) -> some View {
        Text(text).font(AppFont.ui(11)).foregroundStyle(theme.dim).fixedSize(horizontal: false, vertical: true)
    }

    private func outline(_ bad: Bool) -> some View {
        Rectangle().strokeBorder(bad ? theme.red : Color(nsColor: theme.line), lineWidth: 1)
    }
}

/// A fan-out's prompt, from its header's menu, with a button to copy it.
struct FanOutPromptView: View {
    let group: SessionGroup
    let close: () -> Void
    private var theme: AppTheme { .shared }

    var body: some View {
        ZStack {
            theme.backdrop.ignoresSafeArea().onTapGesture(perform: close)
            VStack(alignment: .leading, spacing: 10) {
                Text("\(group.name)'s prompt").fontWeight(.bold).foregroundStyle(theme.yellow)
                if let dir = group.fanOut?.dir, !dir.isEmpty {
                    Text("From \(JobTime.tilde(dir))" + (group.fanOut?.worktree == true ? ", each session in its own worktree" : ""))
                        .font(AppFont.ui(11)).foregroundStyle(theme.dim)
                }
                ScrollView {
                    MarkdownView(group.fanOut?.prompt ?? "", dim: theme.dim, panel: Color(nsColor: theme.line), code: theme.yellow)
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding(8)
                        .textSelection(.enabled)
                }
                .frame(maxHeight: 420)
                .overlay { Rectangle().strokeBorder(Color(nsColor: theme.line), lineWidth: 1) }
                HStack {
                    Spacer()
                    Button("Copy") {
                        NSPasteboard.general.clearContents()
                        NSPasteboard.general.setString(group.fanOut?.prompt ?? "", forType: .string)
                    }
                    Button("Close", action: close).keyboardShortcut(.cancelAction)
                }
            }
            .padding(20)
            .frame(width: 600)
            .fixedSize(horizontal: false, vertical: true)
            .background(theme.bg)
            .overlay { Rectangle().strokeBorder(Color(nsColor: theme.line), lineWidth: 1) }
        }
        .font(AppFont.ui(13))
        .foregroundStyle(theme.fg)
        .onExitCommand(perform: close)
    }
}
