import SwiftUI

/// The release notes, over the window. After an update the new versions come
/// first, then every earlier one. Each change links to its PR, and a breaking
/// release says first what to expect.
struct ReleaseNotesView: View {
    @Bindable var model: ReleaseNotesModel
    let close: () -> Void

    private var theme: AppTheme { .shared }

    var body: some View {
        ZStack {
            theme.backdrop.ignoresSafeArea().onTapGesture(perform: close)
            VStack(alignment: .leading, spacing: 0) {
                header
                Rectangle().fill(Color(nsColor: theme.line)).frame(height: 1)
                ScrollView {
                    LazyVStack(alignment: .leading, spacing: 0) {
                        if model.releases.isEmpty {
                            Text("This build has no release notes.").foregroundStyle(theme.dim).padding(.top, 16)
                        }
                        if !model.new.isEmpty {
                            group(model.new.count == 1 ? "New in this version" : "New since you last looked")
                            ForEach(model.new) { release($0) }
                            group("Earlier versions")
                        }
                        ForEach(model.older) { release($0) }
                    }
                    .padding(.horizontal, 20)
                    .padding(.bottom, 20)
                }
                if model.afterUpdate {
                    Rectangle().fill(Color(nsColor: theme.line)).frame(height: 1)
                    footer
                }
            }
            .frame(width: 720)
            .frame(maxHeight: 640)
            .background(theme.bg)
            .overlay { Rectangle().strokeBorder(Color(nsColor: theme.line), lineWidth: 1) }
            .padding(40)
        }
        .font(AppFont.ui(13))
        .foregroundStyle(theme.fg)
        .onExitCommand(perform: close)
    }

    private var header: some View {
        HStack(spacing: 12) {
            Text("Release Notes").fontWeight(.bold).foregroundStyle(theme.yellow)
            Text(Keymap.hint([("esc", "closes")])).font(AppFont.ui(11)).foregroundStyle(theme.dim)
            Spacer()
            Button(action: close) { Image(systemName: "xmark") }
                .buttonStyle(.plain)
                .help("Close")
        }
        .padding(.horizontal, 16)
        .frame(height: 34)
    }

    private var footer: some View {
        HStack {
            Toggle("Don't show again", isOn: $model.dontShowAgain)
                .help("Ticked, these notes don't open again by themselves. The next update shows its own.")
            Spacer()
            Text("Help → Release Notes opens them again").font(AppFont.ui(11)).foregroundStyle(theme.dim)
            Button("Close", action: close).keyboardShortcut(.defaultAction)
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 10)
    }

    private func group(_ title: String) -> some View {
        Text(title.uppercased())
            .font(AppFont.ui(11))
            .fontWeight(.bold)
            .foregroundStyle(theme.dim)
            .padding(.top, 18)
    }

    private func release(_ r: Release) -> some View {
        VStack(alignment: .leading, spacing: 6) {
            HStack(alignment: .firstTextBaseline, spacing: 8) {
                Link(destination: URL(string: r.url) ?? URL(string: "https://github.com")!) {
                    Text(r.version).fontWeight(.bold).foregroundStyle(theme.magenta)
                }
                .help("Open the release on GitHub")
                Text(r.date).font(AppFont.ui(11)).foregroundStyle(theme.dim)
                if !r.breaking.isEmpty {
                    Text("BREAKING")
                        .font(AppFont.ui(10))
                        .fontWeight(.bold)
                        .padding(.horizontal, 5)
                        .padding(.vertical, 1)
                        .foregroundStyle(theme.bg)
                        .background(theme.red)
                }
            }
            if !r.breaking.isEmpty {
                VStack(alignment: .leading, spacing: 4) {
                    Text("What to expect").fontWeight(.bold).foregroundStyle(theme.red)
                    ForEach(Array(r.breaking.enumerated()), id: \.offset) { change($0.element) }
                }
                .padding(8)
                .frame(maxWidth: .infinity, alignment: .leading)
                .overlay { Rectangle().strokeBorder(theme.red.opacity(0.6), lineWidth: 1) }
            }
            ForEach(r.sections, id: \.title) { section in
                Text(section.title).font(AppFont.ui(11)).foregroundStyle(theme.cyan).padding(.top, 2)
                ForEach(Array(section.changes.enumerated()), id: \.offset) { change($0.element) }
            }
        }
        .padding(.top, 14)
    }

    private func change(_ c: ReleaseChange) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 6) {
            Text("•").foregroundStyle(theme.dim)
            Text(Self.line(c, dim: theme.dim, code: theme.yellow))
            Spacer(minLength: 8)
            if let url = c.url.flatMap(URL.init(string:)), let title = c.linkTitle {
                Link(title, destination: url)
                    .font(AppFont.ui(11))
                    .foregroundStyle(theme.blue)
                    .help(c.pr == nil ? "Open the commit on GitHub" : "Open the PR on GitHub")
            }
        }
        .textSelection(.enabled)
    }

    /// A change's line: its scope, dimmed, then its text.
    static func line(_ c: ReleaseChange, dim: Color, code: Color) -> AttributedString {
        var out = AttributedString()
        if let scope = c.scope {
            var s = AttributedString("\(scope): ")
            s.foregroundColor = dim
            out += s
        }
        return out + inline(c.text, code: code)
    }

    /// A change's text, its inline Markdown shown and its code colored.
    static func inline(_ text: String, code: Color) -> AttributedString {
        let options = AttributedString.MarkdownParsingOptions(interpretedSyntax: .inlineOnlyPreservingWhitespace)
        var out = (try? AttributedString(markdown: text, options: options)) ?? AttributedString(text)
        for run in out.runs where run.inlinePresentationIntent?.contains(.code) == true {
            out[run.range].foregroundColor = code
        }
        return out
    }
}
