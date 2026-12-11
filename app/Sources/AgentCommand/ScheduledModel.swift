import AppKit
import Observation

/// The Scheduled view: the jobs on the left; on the right the selected one and
/// its runs, or the form that adds or edits one.
@Observable
final class ScheduledModel {
    let store: SessionStore
    private(set) var selectedID: String?
    /// The form, while adding or editing a job.
    var draft: JobDraft? {
        didSet {
            if draft != oldValue, draft != nil { scheduleCheck() }
            if draft == nil { newGroup = nil }
            if let agent = draft?.harness, agent != oldValue?.harness { loadSettings(agent) }
        }
    }
    /// The draft as it was when the form opened, to tell whether it changed.
    private(set) var original: JobDraft?
    /// What the daemon makes of the draft.
    private(set) var check = JobCheck()
    private(set) var saving = false
    /// Why the last save, run or check failed.
    private(set) var error: String?
    /// The save was refused: the job changed since the form opened. The form
    /// keeps your changes, and takes the job's new version when it arrives,
    /// so Save again replaces it.
    private(set) var conflicted = false
    /// What just happened, for a moment.
    private(set) var notice: String?
    private(set) var runs: [JobRun] = []
    /// Each kind's settings for scheduled runs, as the daemon lists them.
    private(set) var agentSettings: [String: [AgentSetting]] = [:]
    @ObservationIgnored private var asked: Set<String> = []
    /// Asking whether to delete the selected job.
    var confirmingDelete = false
    /// Asking whether to throw away the form's changes.
    var confirmingDiscard = false
    /// Save was pressed: show every field's problem, not only the ones you've changed.
    private(set) var triedSaving = false

    @ObservationIgnored var close: () -> Void = {}
    @ObservationIgnored var goToSession: (String) -> Void = { _ in }
    /// Picks a folder or a file; nil when cancelled. Tests replace it.
    /// The folder or prompt file being chosen, with the daemon's folders: the
    /// same chooser on this Mac as for a host.
    var chooser: RemoteFolderChooser?
    private(set) var chooserTitle = ""
    /// The draft's prompt file as the daemon read it; nil until it's read.
    private(set) var promptFile: PromptFile?
    /// The daemon's folder and prompt-file ops; tests swap them.
    @ObservationIgnored var folders = RemoteHostsClient()
    @ObservationIgnored var calls: DaemonCalls = DaemonSocketCalls()
    /// How long the form waits after a change before checking it.
    @ObservationIgnored var checkDelay: TimeInterval = 0.3
    @ObservationIgnored private var checkToken = 0
    @ObservationIgnored private var noticeTimer: Timer?
    @ObservationIgnored private var monitor: Any?
    @ObservationIgnored var handlesKey: (NSEvent) -> Bool = { _ in true }

    init(store: SessionStore) {
        self.store = store
    }

    var jobs: [Job] { store.jobs }
    var selected: Job? { jobs.first { $0.id == selectedID } }
    var isEditing: Bool { draft != nil }
    var isDirty: Bool { draft != original }
    /// Save stays pressable while there are problems: pressing it shows them all.
    var canSave: Bool { draft != nil && !saving }

    /// The agent the form or the selected job is for.
    var harness: Harness { draft?.harness ?? selected?.harness ?? .claude }

    /// The settings the form shows: those of the draft's agent (or the selected job's).
    var settings: [AgentSetting] { settings(for: harness) }

    func settings(for harness: Harness) -> [AgentSetting] { agentSettings[harness.kind] ?? [] }

    func sessionName(_ id: String) -> String? {
        (store.sessions + store.archived).first { $0.id == id }?.displayName
    }

    func groupName(_ id: String) -> String {
        store.groups.first { $0.id == id && $0.host.isEmpty }?.name ?? "No group"
    }

    /// The groups and folders a job's schedule group can be in: this Mac's, as
    /// it runs here, at the top (groups nest two levels), not a schedule
    /// group, and in the job's workspace.
    var groupChoices: [SessionGroup] {
        let space = Workspace.key("", draft?.workspaceID.nilIfEmpty ?? Workspace.defaultID)
        return SidebarLayout.nestedGroups(store.groups).map(\.group)
            .filter { $0.host.isEmpty && $0.holdsGroups && $0.workspaceKey == space }
    }

    /// The workspaces a job can be in: this Mac's live ones, as it runs here.
    var workspaceChoices: [Workspace] { SidebarLayout.orderedWorkspaces(store.workspaces).filter { $0.host.isEmpty } }

    /// A workspace's name, for the job's page.
    func workspaceName(_ id: String) -> String {
        let id = id.nilIfEmpty ?? Workspace.defaultID
        return store.workspaces.first { $0.host.isEmpty && $0.id == id }?.title ?? id
    }

    /// Puts the job in a workspace ("" the default): a group in another one is
    /// left, so it's at the workspace's top.
    func setWorkspace(_ id: String) {
        guard var draft else { return }
        draft.workspaceID = id
        newGroup = nil
        let space = Workspace.key("", id.nilIfEmpty ?? Workspace.defaultID)
        if let group = store.groups.first(where: { $0.host.isEmpty && $0.id == draft.groupID }), group.workspaceKey != space {
            draft.groupID = ""
        }
        self.draft = draft
    }

    /// Puts the job in a group, a folder or ("") no group. A folder fills in
    /// the job's path, which can still be changed; a group leaves it as it is.
    func setGroup(_ id: String) {
        newGroup = nil
        put(in: groupChoices.first { $0.id == id }, id: id)
    }

    private func put(in group: SessionGroup?, id: String) {
        guard var draft else { return }
        draft.groupID = id
        if let group, group.isFolder {
            draft.cwd = group.path
        }
        if let group, !group.workspaceID.isEmpty { draft.workspaceID = group.workspaceID == Workspace.defaultID ? "" : group.workspaceID }
        self.draft = draft
    }

    // MARK: A new group or folder

    /// A group or a folder being made from the form.
    struct NewGroup: Equatable {
        var isFolder: Bool
        var name = ""
        var path = ""

        var trimmedName: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }
        var trimmedPath: String { path.trimmingCharacters(in: .whitespacesAndNewlines) }
        var isReady: Bool { !trimmedName.isEmpty && (!isFolder || !trimmedPath.isEmpty) }
    }

    /// The group or folder the form is making; nil when it isn't.
    var newGroup: NewGroup?
    /// Makes a group (with a path, a folder) on this host; tests replace it.
    @ObservationIgnored lazy var makeGroup: (String, String?, @escaping (SessionGroup) -> Void) -> Void = { [unowned self] name, path, made in
        self.store.createGroup(name, path: path, workspace: self.draft?.workspaceID.nilIfEmpty ?? Workspace.defaultID, made: made)
    }

    /// Starts making a group, or a folder at the job's folder.
    func startNewGroup(folder: Bool) {
        let path = folder ? (draft?.cwd ?? "") : ""
        let name = path.isEmpty ? "" : (path as NSString).lastPathComponent
        newGroup = NewGroup(isFolder: folder, name: name, path: path)
    }

    /// Chooses the new folder's path; its name follows the path until it's typed.
    func chooseNewGroupFolder() {
        choose("Choose the new folder's path", file: false) { [weak self] path in
            guard let self, var g = self.newGroup else { return }
            if g.trimmedName.isEmpty || g.trimmedName == (g.trimmedPath as NSString).lastPathComponent { g.name = (path as NSString).lastPathComponent }
            g.path = path
            self.newGroup = g
        }
    }

    func cancelNewGroup() { newGroup = nil }

    /// Makes the group or folder, and puts the job in it.
    func createNewGroup() {
        guard let g = newGroup, g.isReady else { return }
        makeGroup(g.trimmedName, g.isFolder ? g.trimmedPath : nil) { [weak self] group in
            guard let self else { return }
            self.newGroup = nil
            self.put(in: group, id: group.id)
        }
    }

    // MARK: Lifecycle

    func start(editing job: Job? = nil) {
        loadSettings(HarnessList.shared.defaultHarness ?? .claude)
        if let job {
            select(job.id)
            edit()
        } else {
            select(jobs.first?.id)
        }
        monitor = NSEvent.addLocalMonitorForEvents(matching: .keyDown) { [weak self] event in
            guard let self, self.handlesKey(event) else { return event }
            return self.handle(event) ? nil : event
        }
    }

    func stop() {
        noticeTimer?.invalidate()
        if let monitor { NSEvent.removeMonitor(monitor) }
        monitor = nil
    }

    /// Asks the daemon for a harness kind's settings, once.
    private func loadSettings(_ harness: Harness) {
        guard !asked.contains(harness.kind) else { return }
        asked.insert(harness.kind)
        store.loadAgentSettings(harness: harness) { [weak self] in
            self?.agentSettings[harness.kind] = $0
        }
    }

    // MARK: The list

    func select(_ id: String?) {
        guard !isEditing else { return }
        selectedID = id
        confirmingDelete = false
        error = nil
        runs = []
        guard let id else { return }
        if let job = selected { loadSettings(job.harness) }
        store.loadJobRuns(id) { [weak self] runs in
            guard let self, self.selectedID == id else { return }
            self.runs = runs
        }
    }

    func move(by step: Int) {
        guard !jobs.isEmpty else { return }
        let index = jobs.firstIndex { $0.id == selectedID } ?? (step > 0 ? -1 : jobs.count)
        select(jobs[max(0, min(jobs.count - 1, index + step))].id)
    }

    /// The jobs changed under the view (the daemon, or the CLI).
    func jobsChanged() {
        if conflicted { adoptLatest() }
        if let id = selectedID, !jobs.contains(where: { $0.id == id }), !isEditing {
            select(jobs.first?.id)
        } else if let id = selectedID, !isEditing {
            store.loadJobRuns(id) { [weak self] runs in
                guard let self, self.selectedID == id else { return }
                self.runs = runs
            }
        }
    }

    // MARK: The form

    /// A new job, in the workspace you're in on this Mac.
    func newJob() {
        let folder = selected.map(\.cwd) ?? ""
        var draft = JobDraft(folder: folder)
        if let space = store.contextWorkspace, space.host.isEmpty, !space.isDefault { draft.workspaceID = space.id }
        open(draft)
    }

    func edit() {
        guard let selected else { return }
        open(JobDraft(selected))
    }

    func duplicate() {
        guard let selected else { return }
        open(JobDraft(selected).duplicate())
        original = nil // a copy is a change, even before it's edited
    }

    private func open(_ form: JobDraft) {
        error = nil
        triedSaving = false
        check = JobCheck()
        newGroup = nil
        original = form
        draft = form
    }

    /// Closes the form; with unsaved changes, asks first unless force.
    func cancel(force: Bool = false) {
        guard isEditing else { return }
        if isDirty && !force {
            confirmingDiscard = true
            return
        }
        confirmingDiscard = false
        draft = nil
        original = nil
        error = nil
        conflicted = false
        check = JobCheck()
    }

    func save() {
        guard let draft, !saving else { return }
        triedSaving = true
        guard check.isValid else { return }
        saving = true
        error = nil
        store.saveJob(draft.job) { [weak self] result in
            guard let self else { return }
            self.saving = false
            switch result {
            case .success(let job):
                self.draft = nil
                self.original = nil
                self.conflicted = false
                self.select(job.id)
                self.show(draft.isNew ? "Added \(job.name)." : "Saved \(job.name).")
            case .failure(let failure as DaemonError) where failure.code == "conflict":
                self.conflicted = true
                self.adoptLatest()
            case .failure(let failure):
                self.error = failure.localizedDescription
            }
        }
    }

    /// After a refused save: the job as it is now becomes what the form is
    /// measured against, its version goes with the next save, and the error
    /// says what changed. Your edits stay as they are.
    private func adoptLatest() {
        guard let draft, let before = original else { return }
        let name = draft.name.isEmpty ? "This job" : draft.name
        guard let latest = jobs.first(where: { $0.id == draft.id }) else {
            error = "\(name) was deleted while you were editing it. Save adds it again."
            self.draft?.id = ""
            self.draft?.version = ""
            conflicted = false
            return
        }
        guard latest.version != draft.version else {
            error = "\(name) changed while you were editing it. Getting the latest…"
            return // its new version is on its way in the stream
        }
        let now = JobDraft(latest)
        let changed = before.changes(to: now)
        let what = changed.isEmpty ? "" : " (its \(changed.joined(separator: ", ")))"
        error = "\(name) changed while you were editing it\(what), on another device or by hand. "
            + "Your changes are still here: Save again to replace it, or Cancel to keep it as it is now."
        original = now
        self.draft?.version = latest.version
        conflicted = false
    }

    /// Checks the draft a moment after it last changed.
    private func scheduleCheck() {
        checkToken += 1
        let token = checkToken
        DispatchQueue.main.asyncAfter(deadline: .now() + checkDelay) { [weak self] in
            guard let self, token == self.checkToken, let draft = self.draft else { return }
            self.store.checkJob(draft.job) { [weak self] check in
                guard let self, token == self.checkToken else { return }
                self.check = check ?? JobCheck()
                self.error = check == nil ? "Couldn't reach acmd's background service to check the job." : nil
                if let form = check?.form { self.draft?.takeForm(form) } // typed cron moves the controls
            }
        }
    }

    /// Takes a check's errors as if the daemon sent them (tests).
    func receive(check errors: [String: String]) {
        var c = JobCheck()
        c.errors = errors
        check = c
    }

    /// The form's error for a field, if the daemon found one. On a new job, only
    /// once you've changed the field or pressed Save: an empty form isn't wrong yet.
    func problem(_ field: String) -> String? {
        guard let message = check.errors[field] else { return nil }
        guard let draft, let original, draft.isNew, !triedSaving else { return message }
        let changed: Bool = switch field {
        case "name": draft.name != original.name
        case "schedule": draft.builder != original.builder
        case "prompt": draft.prompt != original.prompt || draft.promptFile != original.promptFile
        case "cwd": draft.cwd != original.cwd
        case "harness": draft.harness != original.harness
        default: true
        }
        return changed ? message : nil
    }

    func chooseFolder() {
        choose("Choose the job's folder", file: false) { [weak self] in self?.draft?.cwd = $0 }
    }

    func choosePromptFile() {
        choose("Choose the prompt file: Markdown or text", file: true) { [weak self] path in
            self?.draft?.promptFile = path
            self?.draft?.promptSource = .file
        }
    }

    private func choose(_ title: String, file: Bool, exts: [String]? = nil, then: @escaping (String) -> Void) {
        let c = RemoteFolderChooser(host: nil, picksFile: file, fileExts: exts, client: folders)
        c.choose = { [weak self] path in
            then(path)
            self?.chooser = nil
        }
        chooserTitle = title
        chooser = c
    }

    func closeChooser() { chooser = nil }

    // MARK: Prompt files

    /// What names the draft's prompt file to the daemon: the saved job's own,
    /// while it's the one the job has, or the draft's folder and path.
    var promptFileRef: PromptFileRef? {
        guard let draft, !draft.promptFile.isEmpty else { return nil }
        if !draft.isNew, let original, original.promptFile == draft.promptFile, original.cwd == draft.cwd {
            return PromptFileRef(job_id: draft.id)
        }
        return PromptFileRef(cwd: draft.cwd, path: draft.promptFile)
    }

    /// Reads the draft's prompt file through the daemon, to edit it in place.
    func loadPromptFile() {
        guard let ref = promptFileRef else { return promptFile = nil }
        call("job.prompt.read", ref) { [weak self] (result: Result<PromptFile, Error>) in
            switch result {
            case .success(let file): self?.promptFile = file
            case .failure: self?.promptFile = nil
            }
        }
    }

    /// Writes the editor's text back to the prompt file, through the daemon.
    func savePromptFile(_ text: String) {
        guard var ref = promptFileRef else { return }
        ref.text = text
        call("job.prompt.write", ref) { [weak self] (result: Result<PromptFile, Error>) in
            guard let self else { return }
            switch result {
            case .success(let file):
                self.promptFile = file
                self.scheduleCheck()
            case .failure(let failure):
                self.error = "Couldn't save the prompt file: \(errorText(failure))"
            }
        }
    }

    private func call<Out: Decodable>(_ op: String, _ input: some Encodable, _ done: @escaping (Result<Out, Error>) -> Void) {
        let data = (try? JSONEncoder().encode(input)) ?? Data("{}".utf8)
        calls.call(op, data) { result in
            done(result.flatMap { reply in Result { try JSONDecoder().decode(Out.self, from: reply) } })
        }
    }

    // MARK: Actions on the selected job

    func runNow() {
        guard let job = selected else { return }
        store.runJob(job.id) { [weak self] result in
            guard let self else { return }
            switch result {
            case .success(let run):
                self.show(run.result == "skipped" ? "Skipped: \(run.detail)" : "Started \(job.name).")
                self.select(job.id)
            case .failure(let failure):
                self.error = failure.localizedDescription
                self.select(job.id)
                self.error = failure.localizedDescription
            }
        }
    }

    func togglePause() {
        guard let job = selected else { return }
        store.setJobPaused(job.id, !job.paused)
        show(job.paused ? "Resumed \(job.name)." : "Paused \(job.name).")
    }

    func delete(confirmed: Bool = false) {
        guard let job = selected else { return }
        guard confirmed else {
            confirmingDelete = true
            return
        }
        confirmingDelete = false
        let index = jobs.firstIndex { $0.id == job.id } ?? 0
        store.deleteJob(job.id)
        select(jobs.isEmpty ? nil : jobs[min(index, jobs.count - 1)].id)
        show("Deleted \(job.name).")
    }

    private func show(_ message: String) {
        notice = message
        noticeTimer?.invalidate()
        noticeTimer = Timer.scheduledTimer(withTimeInterval: 3, repeats: false) { [weak self] _ in
            MainActor.assumeIsolated { self?.notice = nil } // a timer on the main run loop
        }
    }

    // MARK: Waking the Mac

    /// Waking the Mac for jobs; nil when the daemon can't.
    var wake: WakeState? { store.wake }
    /// A wake command is running (it may be waiting on the password dialog).
    private(set) var wakeBusy = false

    /// Runs the app's acmd with args, then done(succeeded, output). Tests swap
    /// it, so they never ask for a password or touch the Mac's wakes.
    @ObservationIgnored var runAcmd: (_ args: [String], _ done: @escaping @MainActor (Bool, String) -> Void) -> Void = Acmd.run

    /// Lets acmd wake the Mac: macOS asks for an admin password once.
    func turnWakeOn() {
        wakeCommand(["schedule", "wake", "on"], done: "Waking the Mac is on.")
    }

    /// Clears acmd's wakes and removes its rule (asks for the password again).
    func turnWakeOff() {
        wakeCommand(["schedule", "wake", "off"], done: "Waking the Mac is off.")
    }

    /// Wakes for every job, or only those set to.
    func setWakeAll(_ all: Bool) {
        wakeCommand(["schedule", "wake", "on", "--all=\(all)"],
                    done: all ? "Every job wakes the Mac." : "Only jobs set to wake the Mac do.")
    }

    private func wakeCommand(_ args: [String], done message: String) {
        guard !wakeBusy else { return }
        wakeBusy = true
        error = nil
        runAcmd(args) { [weak self] ok, output in
            guard let self else { return }
            self.wakeBusy = false
            if ok {
                self.show(message)
            } else if !output.contains("canceled") {
                self.error = output.isEmpty ? "Couldn't change waking the Mac." : output
            }
        }
    }

    // MARK: Keys

    /// The view's keys, from the keymap. While the form is open only leaving and saving
    /// are its own; the rest go to the fields.
    func handle(_ event: NSEvent) -> Bool {
        let keys = Keymap.shared
        let combo = KeyCombo(event: event)
        if confirmingDelete || confirmingDiscard {
            switch keys.action(for: combo, among: [.back, .leave, .open]) {
            case .back, .leave:
                confirmingDelete = false
                confirmingDiscard = false
            case .open:
                if confirmingDelete { delete(confirmed: true) } else { cancel(force: true) }
            default: break
            }
            return true
        }
        // There's no pane to split or move to, sidebar to go to, or session to remove, behind Scheduled.
        let covered = KeyAction.paneActions + [.focusSidebar]
        if isEditing {
            switch keys.action(for: combo, among: [.save, .leave, .closePane] + covered) {
            case .save:
                if canSave { save() }
            case .leave, .closePane:
                cancel()
            case nil:
                return false
            default: break
            }
            return true
        }
        let actions: [KeyAction] = [
            .closePane, .rename, .archive, .duplicateJob, .up, .down, .open, .back, .go, .remove,
            .newJob, .editJob, .runJob, .pauseJob,
        ]
        // Not while you write: ⌘B is bold in the prompt.
        switch keys.action(for: combo, among: actions + covered + [.toggleSidebar]) {
        case .closePane, .back: close()
        case .down: move(by: 1)
        case .up: move(by: -1)
        // ⌘R renames and ⇧⌘⌫ archives a session: here, the same keys edit and delete the job.
        case .open, .editJob, .rename: edit()
        case .remove, .archive: delete()
        case .newJob: newJob()
        case .runJob: runNow()
        case .pauseJob: togglePause()
        case .duplicateJob: duplicate()
        case .go:
            if let session = runs.first(where: { !$0.sessionID.isEmpty })?.sessionID {
                goToSession(session)
            }
        case nil:
            return false
        default: break
        }
        return true
    }
}

/// Names a prompt file to the daemon: a saved job's own by id, or a draft's
/// folder and path (internal/ipc.PromptFileRef).
nonisolated struct PromptFileRef: Encodable, Equatable {
    var job_id: String?
    var cwd: String?
    var path: String?
    var text: String?
}

/// A prompt file as the daemon read or wrote it.
nonisolated struct PromptFile: Decodable, Equatable {
    var path = ""
    var text = ""
    var exists = false
}
