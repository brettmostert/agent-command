import Foundation
import Testing

@testable import AgentCommand

private func decode<T: Decodable>(_ json: String) throws -> T {
    try JSONDecoder().decode(T.self, from: Data(json.utf8))
}

@Test func tailscaleStatusDecodes() throws {
    let s: TailscaleStatus = try decode("""
        {"enabled": true, "state": "running", "login": "you@example.com", "tailnet": "example.com", "name": "acmd-mac",
         "dns_name": "acmd-mac.tail1.ts.net", "addresses": ["100.64.0.1"], "key_expiry": "2027-06-01T12:00:00Z", "new": 1}
        """)
    #expect(s.enabled && s.isRunning && !s.needsLogin && s.login == "you@example.com" && s.tailnet == "example.com")
    #expect(s.name == "acmd-mac" && s.dnsName == "acmd-mac.tail1.ts.net" && s.addresses == ["100.64.0.1"])
    #expect(s.expiry { _ in "1 Jun 2027" } == "1 Jun 2027" && !s.expiry().isEmpty)
    let empty: TailscaleStatus = try decode("{}")
    #expect(empty == TailscaleStatus() && empty.state == "off" && empty.expiry().isEmpty)

    let snap: Snapshot = try decode(#"{"tailscale": {"enabled": true, "state": "needs_login", "auth_url": "https://login.tailscale.com/a/x"}}"#)
    #expect(snap.tailscale?.needsLogin == true && snap.tailscale?.authURL == "https://login.tailscale.com/a/x")
    let old: Snapshot = try decode("{}")
    #expect(old.tailscale == nil, "an older daemon has no node")

    let host: RemoteHost = try decode(#"{"name": "studio", "address": "acmd-studio:7433", "tailnet": true}"#)
    #expect(host.tailnet)
    let plain: RemoteHost = try decode(#"{"name": "studio"}"#)
    #expect(!plain.tailnet)

    let peer: TailscalePeer = try decode("""
        {"name": "acmd-studio", "machine": "studio", "dns_name": "acmd-studio.tail1.ts.net", "address": "100.64.0.2",
         "os": "macOS", "online": true, "known": "studio"}
        """)
    #expect(peer.id == "acmd-studio" && peer.title == "studio" && peer.online && peer.known == "studio")
    #expect(peer.dnsName == "acmd-studio.tail1.ts.net" && peer.address == "100.64.0.2" && peer.os == "macOS")
    #expect(TailscalePeer(name: "acmd-x").title == "acmd-x")
}

@Test func tailscaleStatusLine() {
    var s = TailscaleStatus()
    #expect(s.line == "Off" && !s.isFailing)
    s.state = "starting"
    #expect(s.line == "Starting…")
    s.state = "needs_login"
    #expect(s.line == "Waiting to sign in…")
    s.error = "waiting for an admin"
    #expect(s.line == "Waiting to sign in: waiting for an admin")
    s.authURL = "https://login.tailscale.com/a/x"
    #expect(s.line == "Waiting for you to sign in")
    s = TailscaleStatus()
    (s.state, s.name) = ("running", "acmd-mac")
    #expect(s.line == "On, as acmd-mac")
    s.login = "you@example.com"
    #expect(s.line == "On, as acmd-mac, signed in as you@example.com")
    (s.state, s.error) = ("error", "no state folder")
    #expect(s.line == "Can't start: no state folder" && s.isFailing)
}

@Test func theSnapshotFollowsTheNode() {
    var a = SnapshotAssembler()
    _ = a.apply(["type": "snapshot", "rev": 1, "snapshot": [String: Any]()])
    let updated = a.apply(["type": "updated", "rev": 2, "entity": "tailscale", "data": ["state": "running", "enabled": true]])
    #expect(updated)
    let on = try? a.snapshot()
    #expect(on?.tailscale?.isRunning == true)
    let removed = a.apply(["type": "removed", "rev": 3, "entity": "tailscale"])
    #expect(removed)
    let off = try? a.snapshot()
    #expect(off != nil && off?.tailscale == nil)
}

/// What the last call to op sent.
private func input(_ fake: FakeCalls, _ op: String) -> [String: Any]? {
    fake.asked.last(where: { call in call.op == op })?.input
}

@MainActor @Test func tailscaleModelListsYourAcmdsOnceItRuns() {
    let fake = FakeCalls()
    let m = TailscaleModel()
    m.calls = fake
    fake.replies["remote.tailscale.peers"] = [["name": "acmd-studio", "machine": "studio", "online": true]]
    #expect(!m.isOn)
    var st = TailscaleStatus()
    (st.enabled, st.state) = (true, "needs_login")
    m.update(st)
    #expect(m.isOn && fake.ops.isEmpty, "no peers until it's signed in")
    st.state = "running"
    m.update(st)
    #expect(fake.ops == ["remote.tailscale.peers"] && m.peers.map(\.title) == ["studio"])
    m.update(st)
    #expect(fake.ops.count == 1, "nothing changed")

    m.add(m.peers[0])
    #expect(fake.ops.suffix(2) == ["remote.tailscale.add", "remote.tailscale.peers"])
    #expect(input(fake, "remote.tailscale.add")?["peer"] as? String == "acmd-studio")
    #expect(input(fake, "remote.tailscale.add")?["name"] == nil)
    m.add(m.peers[0], name: " mac studio ")
    #expect(input(fake, "remote.tailscale.add")?["name"] as? String == "mac studio")

    fake.failures["remote.tailscale.add"] = "studio is a known host already"
    m.add(m.peers[0])
    #expect(m.error == "studio is a known host already" && m.busy == nil)
    m.logout()
    #expect(m.error == nil && fake.ops.contains("remote.tailscale.logout"))

    m.setOn(false)
    #expect(input(fake, "remote.tailscale.enable")?["enabled"] as? Bool == false)
    st = TailscaleStatus()
    m.update(st)
    #expect(m.peers.isEmpty && !m.isOn)
    let before = fake.ops.count
    m.loadPeers()
    #expect(fake.ops.count == before, "an off node has no peers to read")
    fake.failures["remote.tailscale.enable"] = ""
    m.setOn(true)
    #expect(m.error == "Couldn't change it.")
}
