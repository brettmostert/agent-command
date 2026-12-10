import AppKit
import ServiceManagement
import SwiftUI

/// The parts of the Settings window, in its sidebar.
nonisolated enum SettingsSection: String, CaseIterable, Identifiable {
    case general, harnesses, notifications, popup, speech, scheduled, remote, appearance, keyboard, editor, web, advanced

    var id: String { rawValue }

    var title: String {
        switch self {
        case .general: "General"
        case .harnesses: "Harnesses"
        case .notifications: "Notifications"
        case .popup: "Reply Popup"
        case .speech: "Read Aloud"
        case .scheduled: "Scheduled Jobs"
        case .remote: "Remote"
        case .appearance: "Appearance"
        case .keyboard: "Keyboard"
        case .editor: "Editor"
        case .web: "Web UI"
        case .advanced: "Advanced"
        }
    }

    var icon: String {
        switch self {
        case .general: "gearshape"
        case .harnesses: "sparkles"
        case .notifications: "bell.badge"
        case .popup: "rectangle.on.rectangle"
        case .speech: "speaker.wave.2"
        case .scheduled: "calendar.badge.clock"
        case .remote: "network"
        case .appearance: "paintpalette"
        case .keyboard: "keyboard"
        case .editor: "chevron.left.forwardslash.chevron.right"
        case .web: "globe"
        case .advanced: "wrench.and.screwdriver"
        }
    }
}

/// Everything that can be set, in one window.
struct SettingsView: View {
    @Bindable var model: SettingsModel
    let remote: RemoteSettingsModel
    let store: SessionStore
    let notifier: AppNotifier
    let shortcuts: ShortcutsModel
    let chooseTheme: () -> Void
    let knownHosts: KnownHostsModel
    /// Opens the Remote Hosts browser, at a host when one is given.
    let browseHosts: (String?) -> Void

    var body: some View {
        NavigationSplitView {
            List(SettingsSection.allCases, selection: $model.section) { section in
                // The tag goes last: anything after it hides it from the List, which then
                // selects by `id` (a String) and nothing matches the SettingsSection selection.
                Label(section.title, systemImage: section.icon)
                    .badge(section == .remote ? remote.pendingCount : 0)
                    .tag(section)
            }
            .navigationSplitViewColumnWidth(190)
        } detail: {
            VStack(spacing: 0) {
                if SettingsModel.hostSections.contains(section), !store.remoteHosts.isEmpty {
                    Picker("Settings for", selection: $model.host) {
                        Text("This Mac").tag(String?.none)
                        ForEach(store.remoteHosts) { host in
                            Text(host.name).tag(Optional(host.name))
                        }
                    }
                    .frame(maxWidth: 320, alignment: .leading)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(10)
                }
                if let problem = model.acmd.problem {
                    Label {
                        Text("\(problem.text). The last good settings stay in effect, and changes wait until the file is fixed.")
                    } icon: {
                        Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.yellow)
                    }
                    .textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(10)
                }
                if let error = model.error {
                    HStack(alignment: .firstTextBaseline) {
                        Text(error)
                            .foregroundStyle(.red)
                            .textSelection(.enabled)
                        Spacer()
                        if model.refused != nil {
                            Button("Use Mine") { model.useMine() }
                        }
                    }
                    .frame(maxWidth: .infinity, alignment: .leading)
                    .padding(10)
                }
                page
            }
            .navigationTitle(section.title)
        }
        .onAppear { model.load() }
    }

    private var section: SettingsSection { model.section }

    @ViewBuilder private var page: some View {
        switch section {
        case .keyboard:
            ShortcutsView(model: shortcuts)
        default:
            Form { form }
                .formStyle(.grouped)
                .disabled(!model.loaded && needsAcmd)
        }
    }

    private var needsAcmd: Bool {
        [.harnesses, .notifications, .speech, .editor, .web, .remote].contains(section)
    }

    @ViewBuilder private var form: some View {
        switch section {
        case .general: GeneralSettings(model: model, notifier: notifier)
        case .harnesses: HarnessSettings()
        case .notifications: NotificationSettings(model: model, notifier: notifier)
        case .popup: PopupSettingsForm()
        case .speech: SpeechSettings(model: model)
        case .scheduled: ScheduledSettings(model: model, store: store)
        case .remote:
            RemoteSettings(model: model, remote: remote, store: store, knownHosts: knownHosts, browseHosts: browseHosts)
        case .appearance: AppearanceSettings(model: model, chooseTheme: chooseTheme)
        case .editor: EditorSettings(model: model)
        case .web: WebSettings(model: model, store: store)
        case .advanced: AdvancedSettings(model: model)
        case .keyboard: EmptyView()
        }
    }
}

/// A toggle for one of acmd's settings: it shows the saved value, and saves a change.
struct AcmdToggle: View {
    let title: String
    var note = ""
    let key: String
    let model: SettingsModel
    let value: Bool

    var body: some View {
        Toggle(isOn: Binding(get: { value }, set: { model.set(key, $0) })) {
            Text(title)
            if !note.isEmpty { Text(note) }
        }
        .disabled(model.busy == key)
    }
}

private struct GeneralSettings: View {
    let model: SettingsModel
    let notifier: AppNotifier
    @Bindable private var menuBar = MenuBarPreference.shared
    @Bindable private var releaseNotes = ReleaseNotesPreference.shared
    @State private var atLogin = SMAppService.mainApp.status == .enabled
    @State private var loginError: String?

    var body: some View {
        Section {
            // A closure, not setAtLogin itself: Swift 6.3 crashes making that a Binding's setter.
            Toggle(isOn: Binding(get: { atLogin }, set: { setAtLogin($0) })) {
                Text("Open at login")
                Text("So the reply popup, notifications and the Dock badge are there from the start.")
            }
            if let loginError { Text(loginError).foregroundStyle(.red) }
            Toggle(isOn: $menuBar.shown) {
                Text("Show in the menu bar")
                Text("Its icon opens the Inbox, Scheduled Jobs, Settings and more, even with the window closed.")
            }
            Toggle(isOn: $releaseNotes.shown) {
                Text("Show release notes after updates")
                Text("What changed opens once after each update. Help → Release Notes opens it any time.")
            }
        }
        Section {
            AcmdToggle(
                title: "Agent Remote Control for new sessions",
                note: "Use Claude sessions from claude.ai and the Claude app, and Antigravity sessions from Antigravity's Remote Control. Applies to sessions started or resumed after the change. Remote sessions, between Agent Commands, are under Remote.",
                key: "agent_remote_control", model: model, value: model.values.agentRemoteControl)
        }
        Section {
            Picker(selection: Binding(
                get: { (GoDuration.seconds(model.values.clearAfter) ?? 0) / 86400 },
                set: { model.set("archive.clear_after", $0 == 0 ? "0" : "\(Int(($0 * 24).rounded()))h") }
            )) {
                ForEach(model.clearChoices(current: model.values.clearAfter), id: \.self) { days in
                    Text(SettingsModel.clearLabel(days: days)).tag(days)
                }
            } label: {
                Text("Clear the archive after")
                Text("Deletes archived sessions, and archived groups with nothing left in them. Agents' conversations are kept, so you can still resume them.")
            }
            .disabled(model.busy == "archive.clear_after")
        }
        WorktreeSettings(model: model)
        Section("Warnings") {
            LabeledContent("Warnings you've dismissed") {
                Button("Show Them Again") { notifier.restoreDismissedWarnings() }
                    .disabled(notifier.dismissedWarnings.isEmpty)
            }
        }
    }

    private func setAtLogin(_ on: Bool) {
        do {
            if on { try SMAppService.mainApp.register() } else { try SMAppService.mainApp.unregister() }
            loginError = nil
        } catch {
            loginError = "Couldn't change it: \(error.localizedDescription)"
        }
        atLogin = SMAppService.mainApp.status == .enabled
    }
}

/// Where new worktrees go, and the command run in each before its agent
/// starts. Each is typed, then saved.
struct WorktreeSettings: View {
    let model: SettingsModel
    @State private var folder = ""
    @State private var setup = ""

    var body: some View {
        Section("Worktrees") {
            LabeledContent {
                HStack {
                    TextField("Folder", text: $folder, prompt: Text("acmd's state folder")).labelsHidden().textFieldStyle(.roundedBorder).multilineTextAlignment(.leading).frame(minWidth: 220)
                    Button("Choose…", action: chooseFolder)
                    Button("Save") { model.set("worktrees.folder", folder.trimmingCharacters(in: .whitespaces)) }
                        .disabled(folder.trimmingCharacters(in: .whitespaces) == model.values.worktreesFolder)
                }
            } label: {
                Text("Folder")
                Text("Where new worktrees go, a folder for each repo inside it. Empty puts them in acmd's state folder. A worktree is removed when its session is deleted, unless it has changes; its branch is kept.")
            }
            .disabled(model.busy == "worktrees.folder")
            LabeledContent {
                HStack {
                    TextField("Setup command", text: $setup, prompt: Text("npm install")).labelsHidden().textFieldStyle(.roundedBorder).multilineTextAlignment(.leading).frame(minWidth: 220)
                    Button("Save") { model.set("worktrees.setup", setup.trimmingCharacters(in: .whitespaces)) }
                        .disabled(setup.trimmingCharacters(in: .whitespaces) == model.values.worktreesSetup)
                }
            } label: {
                Text("Setup command")
                Text("Runs in each new worktree before its agent starts, and its output shows in the session. If it fails, the agent doesn't start. A workspace or folder can have its own.")
            }
            .disabled(model.busy == "worktrees.setup")
        }
        .onAppear { (folder, setup) = (model.values.worktreesFolder, model.values.worktreesSetup) }
        .onChange(of: model.values.worktreesFolder) { folder = model.values.worktreesFolder }
        .onChange(of: model.values.worktreesSetup) { setup = model.values.worktreesSetup }
    }

    private func chooseFolder() {
        let panel = NSOpenPanel()
        panel.canChooseDirectories = true
        panel.canChooseFiles = false
        panel.canCreateDirectories = true
        panel.prompt = "Use Folder"
        panel.message = "Choose where new worktrees go."
        if panel.runModal() == .OK, let url = panel.url { folder = url.path }
    }
}

private struct NotificationSettings: View {
    let model: SettingsModel
    let notifier: AppNotifier

    var body: some View {
        let v = model.values
        if notifier.isTurnedOff {
            Section {
                LabeledContent("macOS has notifications turned off for Agent Command.") {
                    Button("Open System Settings") { notifier.openSettings() }
                }
            }
        }
        Section {
            AcmdToggle(title: "Notifications", note: "When the app isn't showing the session.", key: "notify.enabled",
                       model: model, value: v.notify)
        }
        Section("Tell me when a session") {
            AcmdToggle(title: "Needs me", note: "A question or a permission.", key: "notify.on_waiting", model: model, value: v.onWaiting)
            AcmdToggle(title: "Fails", key: "notify.on_error", model: model, value: v.onError)
            AcmdToggle(title: "Finishes a turn", key: "notify.on_done", model: model, value: v.onDone)
            AcmdToggle(title: "Stops", key: "notify.on_paused", model: model, value: v.onPaused)
        }
        .disabled(!v.notify)
        Section {
            wait("Only for turns longer than", key: "notify.done_min_duration", current: v.doneMin, none: "Every turn")
                .disabled(!v.onDone)
            wait("At most one per session every", key: "notify.cooldown", current: v.cooldown, none: "No limit")
            Toggle("Play a sound", isOn: Binding(get: { !v.sound.isEmpty }, set: { model.set("notify.sound", $0 ? "default" : "") }))
                .disabled(model.busy == "notify.sound")
        }
        .disabled(!v.notify)
    }

    private func wait(_ title: String, key: String, current: String, none: String) -> some View {
        Picker(title, selection: Binding(
            get: { GoDuration.seconds(current) ?? 0 },
            set: { model.set(key, "\(Int($0))s") }
        )) {
            ForEach(model.waitChoices(current: current), id: \.self) { seconds in
                Text(seconds == 0 ? none : GoDuration.label(seconds)).tag(seconds)
            }
        }
        .disabled(model.busy == key)
    }
}

private struct PopupSettingsForm: View {
    @Bindable private var settings = PopupSettings.shared

    var body: some View {
        Section {
            Toggle(isOn: $settings.enabled) {
                Text("Reply popup")
                Text("When you're in another app, what your agents send opens in a window over everything. While it's off, you get notifications instead.")
            }
        }
        Section {
            Picker("Opens for", selection: $settings.opens) {
                ForEach(PopupOpens.allCases) { Text($0.label).tag($0) }
            }
            Picker("Style", selection: $settings.style) {
                ForEach(ReplyPopupStyle.allCases) { Text($0.label).tag($0) }
            }
            Toggle("Read each message aloud as it's shown", isOn: $settings.autoPlay)
                .disabled(!SpeechController.shared.isEnabled)
            LabeledContent("Open it from any app", value: Keymap.shared.label(.popupAnywhere))
        }
        .disabled(!settings.enabled)
    }
}

private struct SpeechSettings: View {
    let model: SettingsModel
    private var speech: SpeechController { .shared }

    var body: some View {
        if speech.isSupported { available } else {
            Section { Text("Read aloud isn't available on this Mac: its speech helper isn't installed.").foregroundStyle(.secondary) }
        }
    }

    @ViewBuilder private var available: some View {
        let v = model.values
        Section {
            Toggle(isOn: Binding(get: { speech.isEnabled }, set: { speech.setEnabled($0) })) {
                Text("Read aloud")
                Text("A local voice (Kokoro-82M on MLX) reads messages. Turning it on downloads the model, about 360 MB.")
            }
            if speech.isSettingUp {
                if let progress = speech.setupProgress {
                    ProgressView("Downloading…", value: progress)
                } else {
                    ProgressView("Setting up…")
                }
            } else if let failure = speech.setupFailure {
                LabeledContent {
                    Button("Try Again") { speech.retrySetup() }
                } label: {
                    Text(failure).foregroundStyle(.red)
                }
            }
        }
        Section {
            Picker("Voice", selection: Binding(get: { v.voice }, set: { model.setVoice($0) })) {
                if !model.acmd.voices.contains(v.voice) {
                    Text(v.voice.contains(",") ? "A blend: \(v.voice)" : v.voice).tag(v.voice)
                }
                ForEach(model.acmd.voices, id: \.self) { Text(Self.voiceLabel($0)).tag($0) }
            }
            .disabled(model.busy == "speech.voice")
            SpeedSlider(model: model, saved: v.speed)
            LabeledContent("Hear it") {
                Button("Play a Sample") { model.playSample() }
                    .disabled(!speech.isEnabled || speech.isSettingUp)
            }
            Text("American English voices only for now. A new voice is downloaded when it's chosen.")
                .font(.caption).foregroundStyle(.secondary)
        }
        .disabled(!speech.isEnabled)
    }

    /// "Heart (female)" from "af_heart".
    static func voiceLabel(_ voice: String) -> String {
        let parts = voice.split(separator: "_", maxSplits: 1)
        guard parts.count == 2 else { return voice }
        let kind = parts[0].hasSuffix("f") ? "female" : "male"
        return "\(parts[1].capitalized) (\(kind))"
    }
}

private struct ScheduledSettings: View {
    let model: SettingsModel
    let store: SessionStore

    var body: some View {
        if let wake = store.wake {
            Section {
                Toggle(isOn: Binding(get: { wake.allowed }, set: { model.setWake($0) })) {
                    Text("Wake the Mac for jobs")
                    Text("Wakes it two minutes before a run. Turning it on or off asks for your password once, to add or remove a sudoers rule that only lets acmd set and cancel its own wakes.")
                }
                .disabled(model.busy == "wake")
                Picker("Wake for", selection: Binding(get: { wake.all }, set: { model.setWakeAll($0) })) {
                    Text("Every job").tag(true)
                    Text("Only jobs set to wake it").tag(false)
                }
                .disabled(!wake.allowed || model.busy == "wake")
                if !wake.next.isEmpty { LabeledContent("Next wake", value: wake.next) }
                if !wake.error.isEmpty { Text(wake.error).foregroundStyle(.red) }
            }
        } else {
            Section {
                Text("acmd's background service can't wake this Mac.").foregroundStyle(.secondary)
            }
        }
    }
}

private struct AppearanceSettings: View {
    let model: SettingsModel
    let chooseTheme: () -> Void
    @State private var family = ""
    @State private var size = 13.0

    var body: some View {
        Section {
            LabeledContent("Theme") {
                Button("Choose…", action: chooseTheme)
            }
            Text("Ghostty's themes, previewed as you move through them.").font(.caption).foregroundStyle(.secondary)
        }
        Section("Font") {
            Picker("Family", selection: Binding(get: { family }, set: { family = $0; model.setFontFamily($0) })) {
                ForEach(SettingsModel.monospacedFamilies, id: \.self) { Text($0).tag($0) }
            }
            Stepper(value: Binding(get: { size }, set: { size = $0; model.setFontSize($0) }), in: 8...32, step: 1) {
                LabeledContent("Size", value: "\(Int(size)) pt")
            }
            Button("Use the Defaults") {
                model.setFontFamily(nil)
                model.setFontSize(nil)
                fill()
            }
            Text("Terminals change straight away; the app's own text follows the family after a restart.")
                .font(.caption).foregroundStyle(.secondary)
        }
        .onAppear(perform: fill)
    }

    private func fill() {
        family = model.fontFamily
        size = model.fontSize
    }
}

private struct EditorSettings: View {
    let model: SettingsModel
    @State private var custom = ""

    static let presets: [(String, String)] = [
        ("", "Ask the first time"), ("vscode", "Visual Studio Code"), ("cursor", "Cursor"), ("zed", "Zed"),
        ("idea", "IntelliJ IDEA"), ("custom", "Another command"),
    ]

    var body: some View {
        let v = model.values
        Section {
            Picker("Open folders in", selection: Binding(
                get: { v.editorPreset },
                set: { preset in
                    if preset == "custom" {
                        custom = custom.isEmpty ? "nvim {dir}" : custom
                    } else if !preset.isEmpty {
                        model.setEditor(preset)
                    }
                })) {
                    ForEach(Self.presets, id: \.0) { Text($0.1).tag($0.0) }
                }
                .disabled(model.busy == "editor.preset")
            if v.editorPreset == "custom" || !custom.isEmpty {
                LabeledContent("Command") {
                    HStack {
                        TextField("nvim {dir}", text: $custom).labelsHidden()
                        Button("Save") { model.setEditor("custom", command: ShellWords.split(custom)) }
                            .disabled(ShellWords.split(custom).isEmpty)
                    }
                }
                Text("{dir} is the folder, added at the end if left out. For a file clicked in a terminal: {file}, {line} and {col}, or the file is added at the end.").font(.caption).foregroundStyle(.secondary)
            }
        }
        Section {
            Picker("Runs", selection: Binding(get: { v.editorRunIn }, set: { model.set("editor.run_in", $0) })) {
                Text("In the background (an app)").tag("background")
                Text("In a terminal tab").tag("tab")
            }
            Picker("Opens", selection: Binding(get: { v.editorTarget }, set: { model.set("editor.target", $0) })) {
                Text("The session's folder").tag("cwd")
                Text("Its git repository's top folder").tag("git_root")
            }
        }
        .onAppear { if v.editorPreset == "custom" { custom = ShellWords.join(v.editorCommand) } }
    }
}

/// Agent Command in a browser, which the daemon serves on this Mac.
private struct WebSettings: View {
    let model: SettingsModel
    let store: SessionStore
    @State private var port = ""

    var body: some View {
        let v = model.values
        if let web = store.web {
            Section {
                Toggle(isOn: Binding(get: { v.webEnabled }, set: { model.set("web.enabled", $0) })) {
                    Text("Web UI")
                    Text("Agent Command in a browser on this Mac. Only programs of your own account can connect, so there's no sign-in.")
                }
                .disabled(model.busy == "web.enabled")
                LabeledContent("Status") {
                    HStack {
                        Text(web.line)
                            .foregroundStyle(web.enabled && !web.listening && !web.error.isEmpty ? .red : .secondary)
                            .textSelection(.enabled)
                        if let page = web.page {
                            Button("Open") { NSWorkspace.shared.open(page) }
                            Button("Copy") { Clipboard.copy(web.url) }
                        }
                    }
                }
                LabeledContent {
                    HStack {
                        TextField(String(WebState.defaultPort), text: $port).labelsHidden().frame(width: 80)
                        Button("Save") {
                            if let n = RemoteSettingsModel.port(port) { model.set("web.port", String(n)) }
                        }
                        .disabled(RemoteSettingsModel.port(port).map { $0 == v.webPort } ?? true)
                    }
                } label: {
                    Text("Port")
                    Text("If another program has it, the web UI doesn't start. A browser keeps its own settings for each port.")
                }
                Text("To use it from another machine, make a tunnel there: ssh -L \(String(v.webPort)):localhost:\(String(v.webPort)) <this Mac>.")
                    .font(.caption).foregroundStyle(.secondary).textSelection(.enabled)
            }
            .onAppear { port = String(v.webPort) }
            .onChange(of: v.webPort) { port = String(v.webPort) }
        } else {
            Section {
                Text("acmd's background service has no web UI. Upgrade acmd to use it.").foregroundStyle(.secondary)
            }
        }
    }
}

private struct AdvancedSettings: View {
    let model: SettingsModel

    var body: some View {
        Section("Setup") {
            LabeledContent("The agents' hooks and the background service") {
                HStack {
                    Button("Check") { model.checkSetup() }
                    Button("Repair") { model.repairSetup() }
                }
                .disabled(model.busy == "doctor")
            }
            if model.busy == "doctor" { ProgressView().controlSize(.small) }
            if let report = model.report {
                Text(report)
                    .font(.system(.caption, design: .monospaced))
                    .textSelection(.enabled)
                    .frame(maxWidth: .infinity, alignment: .leading)
            }
        }
        Section("Files") {
            file("acmd's settings", path: model.acmd.path)
            file("Ghostty settings for the app's terminals", path: AppFont.configPath)
        }
    }

    private func file(_ title: String, path: String) -> some View {
        LabeledContent {
            HStack {
                Button("Open") { NSWorkspace.shared.open(URL(fileURLWithPath: path)) }
                Button("Show in Finder") { NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: path)]) }
            }
            .disabled(path.isEmpty || !FileManager.default.fileExists(atPath: path))
        } label: {
            Text(title)
            Text(NSString(string: path).abbreviatingWithTildeInPath)
        }
    }
}

/// Saves the speed once you let go, not at every step on the way.
private struct SpeedSlider: View {
    let model: SettingsModel
    let saved: Double
    @State private var speed = 1.0

    var body: some View {
        LabeledContent("Speed") {
            HStack {
                Slider(value: $speed, in: 0.5...2, step: 0.05) { editing in
                    if !editing, speed != saved { model.set("speech.speed", String(format: "%.2f", speed)) }
                }
                .frame(maxWidth: 220)
                Text(String(format: "%.2f×", speed)).monospacedDigit().frame(width: 48, alignment: .trailing)
            }
        }
        .onAppear { speed = saved }
        .onChange(of: saved) { speed = saved }
    }
}
