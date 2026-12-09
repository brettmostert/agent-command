import Foundation

/// Carries one call to the daemon: its op and input as JSON, and the reply's
/// JSON back on the main queue. Tests swap it for one that answers itself.
protocol DaemonCalls {
    func call(_ op: String, _ input: Data, done: @escaping (Result<Data, Error>) -> Void)
}

/// The daemon on its socket, through the app's DaemonClient.
nonisolated struct DaemonSocketCalls: DaemonCalls {
    var client = DaemonClient.shared

    func call(_ op: String, _ input: Data, done: @escaping (Result<Data, Error>) -> Void) {
        Task { @MainActor in
            do {
                done(.success(try await client.raw(op, input)))
            } catch {
                done(.failure(error))
            }
        }
    }
}

/// A known host to add, or the changes to one (internal/ipc.RemoteHostEdit).
/// For an edit, host names the entry, and what's nil stays as it is.
nonisolated struct RemoteHostEdit: Encodable, Equatable {
    var host: String?
    var name: String?
    var address: String?
    var fingerprint: String?
    var cert: String?
    /// The host's version as the form loaded it: an edit from an older one
    /// is refused ("conflict").
    var version: String?
}

/// The client daemon's Remote host ops (internal/ipc/remotehosts.go). The app
/// never talks to a host itself: the daemon does, and sessions added from one
/// attach through a socket here, as this Mac's own do.
struct RemoteHostsClient {
    var calls: DaemonCalls = DaemonSocketCalls()

    nonisolated private struct Ref: Encodable {
        var host: String?
        var id: String?
    }

    nonisolated private struct FolderRequest: Encodable {
        let host: String
        let path: String
        var hidden: Bool?
        var files: Bool?
        var exts: [String]?
    }

    nonisolated private struct NewRequest: Encodable {
        let host: String
        let dir: String
        var harness_id: String?
        var harness_kind: String?
        /// A session from the same host to put it in a set with, for a split.
        var set_with: String?
        /// The host's group it goes in; nil is no group.
        var group_id: String?
        /// The host's workspace it goes in when it's in no group; nil is its default.
        var workspace_id: String?
        /// A new worktree of the host's repo, on branch acmd/<branch>.
        var worktree: Bool?
        var branch: String?
    }

    nonisolated private struct Nothing: Decodable {}

    private func call<Out: Decodable>(_ op: String, _ input: some Encodable, _ done: @escaping (Result<Out, Error>) -> Void) {
        let data: Data
        do {
            data = try JSONEncoder().encode(input)
        } catch {
            return done(.failure(error))
        }
        calls.call(op, data) { result in
            done(result.flatMap { reply in Result { try JSONDecoder().decode(Out.self, from: reply) } })
        }
    }

    // MARK: Known hosts

    func addHost(_ edit: RemoteHostEdit, done: @escaping (Result<RemoteHost, Error>) -> Void) {
        call("remote.hosts.add", edit, done)
    }

    func editHost(_ edit: RemoteHostEdit, done: @escaping (Result<RemoteHost, Error>) -> Void) {
        call("remote.hosts.edit", edit, done)
    }

    /// The known hosts, as they are now.
    func hosts(done: @escaping (Result<[RemoteHost], Error>) -> Void) {
        call("remote.hosts", Ref(), done)
    }

    /// Forgets a host, and removes the sessions added from it here (not on the host).
    func removeHost(_ name: String, done: @escaping (Error?) -> Void) {
        call("remote.hosts.remove", Ref(host: name)) { (result: Result<Nothing, Error>) in done(result.failure) }
    }

    /// Connects now, without waiting out the backoff: a disconnected host too.
    func connect(_ name: String, done: @escaping (Result<RemoteHost, Error>) -> Void) {
        call("remote.hosts.connect", Ref(host: name), done)
    }

    /// Closes the connection, and nothing connects it until connect.
    func disconnect(_ name: String, done: @escaping (Result<RemoteHost, Error>) -> Void) {
        call("remote.hosts.disconnect", Ref(host: name), done)
    }

    // MARK: Sessions

    func browse(_ host: String, done: @escaping (Result<RemoteBrowse, Error>) -> Void) {
        call("remote.browse", Ref(host: host), done)
    }

    /// Starts a session on a host: it shows here in the host's tree.
    /// setWith is a session from the same host to put it in a set with (a split).
    /// worktree starts it in a new worktree there, on branch acmd/<worktree>:
    /// "" is named after the session. nil: none.
    func newSession(host: String, dir: String, harness: (id: String, kind: String)?, setWith: String? = nil, group: String? = nil,
                    workspace: String? = nil, worktree: String? = nil, done: @escaping (Result<Session, Error>) -> Void) {
        call("remote.new", NewRequest(host: host, dir: dir, harness_id: harness?.id, harness_kind: harness?.kind, set_with: setWith,
                                      group_id: group, workspace_id: workspace?.nilIfEmpty, worktree: worktree.map { _ in true },
                                      branch: worktree?.nilIfEmpty), done)
    }

    // MARK: Folders and harnesses

    /// The folders of recent sessions: a host's, or (host nil) this Mac's.
    func recentFolders(host: String?, done: @escaping (Result<RemoteFolderList, Error>) -> Void) {
        if let host {
            call("remote.folders.recent", Ref(host: host), done)
        } else {
            call("folders.recent", Ref(), done)
        }
    }

    /// A folder's subfolders, and with files its Markdown and text files: path is
    /// absolute, or from home ("" is home). host nil is this Mac.
    func listFolders(host: String?, path: String, hidden: Bool = false, files: Bool = false, exts: [String]? = nil,
                     done: @escaping (Result<RemoteFolderList, Error>) -> Void) {
        let request = FolderRequest(host: host ?? "", path: path, hidden: hidden ? true : nil, files: files ? true : nil, exts: exts)
        call(host == nil ? "folders.list" : "remote.folders.list", request, done)
    }

    func makeFolder(host: String?, path: String, done: @escaping (Result<RemoteFolder, Error>) -> Void) {
        call(host == nil ? "folders.mkdir" : "remote.folders.mkdir", FolderRequest(host: host ?? "", path: path), done)
    }

    func harnesses(host: String, done: @escaping (Result<RemoteHarnesses, Error>) -> Void) {
        call("remote.harnesses", Ref(host: host), done)
    }
}

extension Result {
    var failure: Failure? {
        if case .failure(let error) = self { return error }
        return nil
    }
}

/// An error's message, as the daemon gave it.
func errorText(_ error: Error) -> String {
    (error as? LocalizedError)?.errorDescription ?? error.localizedDescription
}
