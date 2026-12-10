import Foundation
import Observation

// acmd's own Tailscale node (internal/ipc/tailscale.go): the daemon runs it,
// and the app shows it and turns it on. Missing fields are their defaults, so
// an older or newer acmd still reads.

private extension KeyedDecodingContainer {
    nonisolated func value<T: Decodable>(_ key: Key, _ fallback: T) -> T {
        (try? decodeIfPresent(T.self, forKey: key)) ?? fallback
    }
}

/// The node: on or off, signed in as whom, and where to sign in.
nonisolated struct TailscaleStatus: Decodable, Equatable {
    /// "off", "starting", "needs_login", "running" or "error".
    var state = "off"
    var enabled = false
    /// Where to sign in, while it waits for you to.
    var authURL = ""
    var login = ""
    var tailnet = ""
    /// Its name on the tailnet: acmd-<machine>.
    var name = ""
    var dnsName = ""
    var addresses: [String] = []
    var keyExpiry = ""
    var error = ""

    enum CodingKeys: String, CodingKey {
        case state, enabled, login, tailnet, name, addresses, error
        case authURL = "auth_url", dnsName = "dns_name", keyExpiry = "key_expiry"
    }

    init() {}

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        state = c.value(.state, "off")
        enabled = c.value(.enabled, false)
        authURL = c.value(.authURL, "")
        login = c.value(.login, "")
        tailnet = c.value(.tailnet, "")
        name = c.value(.name, "")
        dnsName = c.value(.dnsName, "")
        addresses = c.value(.addresses, [])
        keyExpiry = c.value(.keyExpiry, "")
        error = c.value(.error, "")
    }

    var isRunning: Bool { state == "running" }
    var needsLogin: Bool { state == "needs_login" }

    /// A few words for Settings.
    var line: String {
        switch state {
        case "starting": "Starting…"
        case "needs_login": authURL.isEmpty ? (error.isEmpty ? "Waiting to sign in…" : "Waiting to sign in: \(error)") : "Waiting for you to sign in"
        case "running": login.isEmpty ? "On, as \(name)" : "On, as \(name), signed in as \(login)"
        case "error": "Can't start: \(error)"
        default: "Off"
        }
    }

    var isFailing: Bool { state == "error" }

    /// When its key expires, as a date, or "" when it doesn't.
    func expiry(_ format: (Date) -> String = { $0.formatted(date: .abbreviated, time: .omitted) }) -> String {
        guard let date = RemoteTime.parse(keyExpiry) else { return "" }
        return format(date)
    }
}

/// One of your other acmds on the tailnet (internal/ipc.TailscalePeer).
nonisolated struct TailscalePeer: Decodable, Equatable, Identifiable {
    var name = ""
    var machine = ""
    var dnsName = ""
    var address = ""
    var os = ""
    var online = false
    /// The known host it's added as here, if it is.
    var known = ""

    var id: String { name }

    enum CodingKeys: String, CodingKey {
        case name, machine, address, os, online, known
        case dnsName = "dns_name"
    }

    init(name: String, machine: String = "", online: Bool = false, known: String = "") {
        (self.name, self.machine, self.online, self.known) = (name, machine, online, known)
    }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        name = c.value(.name, "")
        machine = c.value(.machine, "")
        dnsName = c.value(.dnsName, "")
        address = c.value(.address, "")
        os = c.value(.os, "")
        online = c.value(.online, false)
        known = c.value(.known, "")
    }

    var title: String { machine.isEmpty ? name : machine }
}

/// Tailscale, for Settings → Remote: the node, and your other acmds on the
/// tailnet to add as hosts. It calls the daemon's remote.tailscale.* ops.
@Observable final class TailscaleModel {
    /// From the daemon's snapshot; nil from a daemon without it.
    private(set) var status: TailscaleStatus?
    private(set) var peers: [TailscalePeer] = []
    private(set) var error: String?
    /// The change in progress ("on", "logout" or "add:<peer>"), so its control can wait.
    private(set) var busy: String?

    @ObservationIgnored var calls: DaemonCalls = DaemonSocketCalls()

    var isOn: Bool { status?.enabled ?? false }

    /// Takes the status from a snapshot. Once the node runs, and as it
    /// changes, your acmds are read again.
    func update(_ new: TailscaleStatus?) {
        guard new != status else { return }
        status = new
        if new?.isRunning == true { loadPeers() } else { peers = [] }
    }

    func loadPeers() {
        guard status?.isRunning == true else { return }
        call("remote.tailscale.peers", Nothing()) { [weak self] (result: Result<[TailscalePeer], Error>) in
            if case .success(let list) = result { self?.peers = list }
        }
    }

    func setOn(_ on: Bool) {
        change("remote.tailscale.enable", Enable(enabled: on), key: "on")
    }

    func logout() {
        change("remote.tailscale.logout", Nothing(), key: "logout")
    }

    /// Adds a peer as a known host, named after its machine unless name is given.
    func add(_ peer: TailscalePeer, name: String = "") {
        let name = name.trimmingCharacters(in: .whitespacesAndNewlines)
        change("remote.tailscale.add", Add(peer: peer.name, name: name.isEmpty ? nil : name), key: "add:\(peer.name)")
    }

    // MARK: The daemon

    nonisolated private struct Nothing: Codable {}
    nonisolated struct Enable: Encodable { let enabled: Bool }
    nonisolated struct Add: Encodable {
        let peer: String
        var name: String?
    }

    private func call<Out: Decodable>(_ op: String, _ input: some Encodable, _ done: @escaping (Result<Out, Error>) -> Void) {
        let data = (try? JSONEncoder().encode(input)) ?? Data("{}".utf8)
        calls.call(op, data) { result in
            done(result.flatMap { reply in Result { try JSONDecoder().decode(Out.self, from: reply) } })
        }
    }

    private func change(_ op: String, _ input: some Encodable, key: String) {
        busy = key
        error = nil
        calls.call(op, (try? JSONEncoder().encode(input)) ?? Data("{}".utf8)) { [weak self] result in
            guard let self else { return }
            self.busy = nil
            if case .failure(let failure) = result {
                let why = errorText(failure)
                self.error = why.isEmpty ? "Couldn't change it." : why
            }
            self.loadPeers()
        }
    }
}
