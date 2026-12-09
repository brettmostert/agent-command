import AppKit
import SwiftUI

/// What the workspace form edits: a name, a description, a folder and links.
/// It checks them as the daemon does, so Save says what's wrong first.
nonisolated struct WorkspaceDraft: Equatable {
    var name = ""
    var description = ""
    /// Its folder: new groups and sessions in it start there. "" is none: a
    /// virtual workspace.
    var path = ""
    var links: [WorkspaceLink] = []
    /// The command run in each new worktree made from inside it. "" is none.
    var worktreeSetup = ""

    init(name: String = "", description: String = "", path: String = "", links: [WorkspaceLink] = [], worktreeSetup: String = "") {
        (self.name, self.description, self.path, self.links) = (name, description, path, links)
        self.worktreeSetup = worktreeSetup
    }

    /// A workspace's own, to edit.
    init(_ workspace: Workspace) {
        self.init(name: workspace.name, description: workspace.description, path: workspace.path, links: workspace.links,
                  worktreeSetup: workspace.worktreeSetup)
    }

    /// The setup command as it's saved: trimmed.
    var cleanSetup: String { worktreeSetup.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// The links as they're saved: trimmed, and the empty ones left out.
    var cleanLinks: [WorkspaceLink] {
        links.map { WorkspaceLink(name: $0.name.trimmingCharacters(in: .whitespaces), url: $0.url.trimmingCharacters(in: .whitespaces)) }
            .filter { !$0.name.isEmpty || !$0.url.isEmpty }
    }

    /// What stops it being saved, or nil.
    var problem: String? {
        if name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { return "Give it a name." }
        for link in cleanLinks {
            if link.url.isEmpty { return "The link \(link.name) has no URL." }
            guard let url = URL(string: link.url), let scheme = url.scheme, !scheme.isEmpty, link.url.contains(":") else {
                return "\(link.url) isn't a URL: give its scheme too, as in https://example.com."
            }
        }
        return nil
    }

    /// Adds an empty link to fill in.
    mutating func addLink() { links.append(WorkspaceLink()) }

    mutating func removeLink(at index: Int) {
        if links.indices.contains(index) { links.remove(at: index) }
    }
}

/// The form for a new workspace, or for editing one: its name, description,
/// folder and links.
struct WorkspaceFormView: View {
    let title: String
    let close: () -> Void
    /// Asks for a folder, starting at the path given, and hands it back.
    let choosePath: (String?, @escaping (String) -> Void) -> Void
    let save: (WorkspaceDraft) -> Void

    @State private var draft: WorkspaceDraft
    @State private var tried = false
    @FocusState private var nameFocused: Bool

    init(title: String, draft: WorkspaceDraft = WorkspaceDraft(), close: @escaping () -> Void,
         choosePath: @escaping (String?, @escaping (String) -> Void) -> Void, save: @escaping (WorkspaceDraft) -> Void) {
        self.title = title
        self.close = close
        self.choosePath = choosePath
        self.save = save
        _draft = State(initialValue: draft)
    }

    private var theme: AppTheme { .shared }

    var body: some View {
        ZStack {
            theme.backdrop.ignoresSafeArea().onTapGesture(perform: close)
            VStack(alignment: .leading, spacing: 10) {
                Text(title).fontWeight(.bold).foregroundStyle(theme.yellow)
                field("Name") {
                    TextField("Work", text: $draft.name).textFieldStyle(.plain).focused($nameFocused).padding(6).overlay { outline() }
                }
                field("Description") {
                    TextField("What it's for", text: $draft.description).textFieldStyle(.plain).padding(6).overlay { outline() }
                }
                field("Folder") {
                    HStack {
                        Text(draft.path.isEmpty ? "None: new groups and sessions ask, as they do today" : JobTime.tilde(draft.path))
                            .foregroundStyle(draft.path.isEmpty ? theme.dim : theme.fg)
                            .lineLimit(1)
                            .truncationMode(.head)
                        Spacer()
                        Button("Choose…") { choosePath(draft.path.nilIfEmpty) { draft.path = $0 } }
                        if !draft.path.isEmpty { Button("Clear") { draft.path = "" } }
                    }
                }
                field("Worktree setup command") {
                    VStack(alignment: .leading, spacing: 4) {
                        TextField("npm install", text: $draft.worktreeSetup).textFieldStyle(.plain).padding(6).overlay { outline() }
                        Text("Runs in each new worktree made from inside it, before its agent starts. A folder's own comes first.")
                            .font(AppFont.ui(11)).foregroundStyle(theme.dim)
                    }
                }
                field("Links") {
                    VStack(alignment: .leading, spacing: 6) {
                        ForEach(draft.links.indices, id: \.self) { i in
                            HStack(spacing: 6) {
                                TextField("Name (optional)", text: $draft.links[i].name).textFieldStyle(.plain).padding(6)
                                    .frame(width: 160).overlay { outline() }
                                TextField("https://…", text: $draft.links[i].url).textFieldStyle(.plain).padding(6).overlay { outline() }
                                Button { draft.removeLink(at: i) } label: { Image(systemName: "minus.circle") }
                                    .buttonStyle(.borderless)
                                    .help("Remove this link")
                            }
                        }
                        Button("Add Link") { draft.addLink() }
                    }
                }
                if tried, let problem = draft.problem {
                    Label(problem, systemImage: "exclamationmark.triangle.fill").font(AppFont.ui(11)).foregroundStyle(theme.red)
                }
                HStack {
                    Spacer()
                    Button("Cancel", action: close).keyboardShortcut(.cancelAction)
                    Button("Save") {
                        tried = true
                        if draft.problem == nil { save(draft) }
                    }
                    .keyboardShortcut(.return, modifiers: .command)
                }
            }
            .padding(20)
            .frame(width: 560)
            .background(theme.bg)
            .overlay { Rectangle().strokeBorder(Color(nsColor: theme.line), lineWidth: 1) }
        }
        .font(AppFont.ui(13))
        .foregroundStyle(theme.fg)
        .onExitCommand(perform: close)
        .onAppear { nameFocused = true }
    }

    private func field(_ label: String, @ViewBuilder _ content: () -> some View) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Text(label).font(AppFont.ui(11)).foregroundStyle(theme.dim)
            content()
        }
    }

    private func outline() -> some View { Rectangle().strokeBorder(Color(nsColor: theme.line), lineWidth: 1) }
}
