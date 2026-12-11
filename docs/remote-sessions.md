# Remote sessions

Remote sessions let one Agent Command use the sessions that run on another. Once you pair a Mac with a host, it shows the host's workspaces, sessions, groups and sets in its sidebar, as the host arranges them, and you open them, type in them, answer their questions and get their notifications, as if they ran there. They keep running on the host.

This is separate from **Agent Remote Control** (Settings → General, `acmd agent-remote-control`), which starts Claude and Antigravity sessions with `--remote-control` so you can use them from claude.ai, the Claude app or Antigravity. Remote sessions are between two Agent Commands, and don't involve Anthropic or Google.

The app steps below are for the macOS app. On Linux, the daemon and `acmd` do everything the CLI steps show, but the Linux app doesn't have the Remote screens yet.

- [Concepts](#concepts)
- [Quick start on a local network](#quick-start-on-a-local-network)
- [Over the internet with Tailscale](#over-the-internet-with-tailscale)
- [Over the internet with Cloudflare Tunnel](#over-the-internet-with-cloudflare-tunnel)
- [Using your own certs](#using-your-own-certs)
- [Ports](#ports)
- [What clients can do, and security](#what-clients-can-do-and-security)
- [CLI reference](#cli-reference)
- [Troubleshooting](#troubleshooting)
- [Configuration reference](#configuration-reference)

## Concepts

- **Host:** the Mac where the sessions run.
- **Client:** the Mac that uses them. One Mac can be both: a host for some machines, and a client of others.
- **Hosting:** the host's listener for clients. It's off by default. When it's on, it listens on `localhost:7433` unless you choose otherwise.
- **Direct Connect:** what a paired client gets: the whole host, every workspace, session, group, set and scheduled job, as the host has them, limited by its pairing's scope (read, act or admin). A change it makes is made on the host, and every client of the host sees it.
- **Remote (shared) session:** a session marked with the Remote switch shows as "shared", with how many clients are attached. It's what sharing a session with another person will build on; it doesn't limit what a paired client sees.
- **Identity and fingerprints:** each Mac has a cert and key. acmd makes them the first time they're needed, or you use your own. A Mac is known by its cert's **fingerprint**: `SHA256:` followed by 43 characters, the SHA-256 of the cert in base64. `acmd remote identity` shows it, and so does Settings → Remote → Identity. There's no certificate authority: each side pins the other's fingerprint.
- **Authorized clients:** on the host, the clients allowed in, by fingerprint. acmd keeps them in its database; ones you list in config.toml (`[[remote.authorized_clients]]`) count too.
- **Pending requests:** a client the host doesn't know is refused, and its request waits on the host for you to approve or deny. Nothing is ever approved by itself. A request is kept for 24 hours after the client last tried.
- **Known hosts:** on the client, the hosts it connects to, each with a name, an address (`host:port`) and the fingerprint it expects. acmd keeps them in its database; ones you list in config.toml (`[[remote.hosts]]`) count too. A host's sessions show in the sidebar with a "↗ host" badge, in the host's own groups, and still run on the host.

The apps and the CLI never touch the network. They talk to their own Mac's background service (the daemon), and the two daemons talk to each other:

```
   Client Mac                                         Host Mac
  ┌──────────────────────┐                          ┌──────────────────────┐
  │ app, acmd            │                          │ app, acmd            │
  │      │ unix socket   │                          │      │ unix socket   │
  │      ▼               │   mutual TLS 1.3         │      ▼               │
  │ acmd daemon ─────────┼──────────────────────────┼─▶ Hosting (:7433)    │
  │   client identity    │  each side pins the      │   host identity      │
  │   known hosts        │  other's fingerprint     │   authorized clients │
  │   each host's tree   │                          │   its sessions       │
  └──────────────────────┘                          └──────────────────────┘
```

Both sides show a cert (mutual TLS). The client checks that the host's cert has the fingerprint it pinned, and the host checks that the client's fingerprint is authorized. Then the two daemons check they speak the same protocol version, and every call and terminal stream runs inside that one encrypted connection.

## Quick start on a local network

Two Macs on the same network: the **host** runs the sessions, the **client** uses them. Each step has the app's way and the command line's way. They do the same thing.

### 1. On the host: turn Hosting on

Clients on other machines can only reach Hosting when it listens on all interfaces.

- **App:** Settings → Remote → Hosting. Set **Listen on** to **All interfaces**, then turn **Hosting** on. The **Status** line shows the address and port it's listening on.
- **CLI:**

  ```sh
  acmd config set remote.host.listen all
  acmd remote hosting on
  acmd remote status
  ```

Note the port (7433 unless it was taken: see [Ports](#ports)) and the host's name or IP address on the network, such as `studio-mac.local`. Then get the host's fingerprint, to give to the client:

- **App:** Settings → Remote → Identity → **This Mac's fingerprint**, with Copy.
- **CLI:** `acmd remote identity`.

### 2. On the client: add the host

- **App:** Settings → Remote → Known hosts → **Add Host…**. Give it a name (such as `studio`), its address (`studio-mac.local:7433`), and paste its fingerprint, or choose the host's cert file.
- **CLI:**

  ```sh
  acmd remote add studio studio-mac.local:7433 --fingerprint SHA256:…
  ```

  The output shows this Mac's own fingerprint, for the host to check in the next step.

The client then tries to connect. The host doesn't know it yet, so the host keeps its request, and the client shows **Waiting for approval**.

### 3. On the host: approve the request

- **App:** Settings → Remote → Pending requests. A new request also puts a badge on the Remote section and sends a notification with **Approve**. Check that the fingerprint matches the one the client showed, then **Approve…** (you can give it a name).
- **CLI:**

  ```sh
  acmd remote requests                       # shows each request's id and fingerprint
  acmd remote requests approve <id> --name laptop
  ```

If you already have the client's fingerprint or cert file, you can authorize it before it ever connects: **Add Client…** under Authorized clients, or `acmd remote authorize <fingerprint|cert-file> --name laptop`.

### 4. Use the host's sessions on the client

Once the host approves the client, its sessions show on the client: there's nothing to mark. (On the host, **Turn Remote On** in a session's menu, or `acmd remote on <session>`, marks a session as shared: it shows "shared" and how many clients are attached.)

On the client:

- **App:** nothing to do: once a host is known and connected, its sessions show in the sidebar, after this Mac's, **arranged as the host has them**: its workspaces (its default named "studio (remote)", the others "Work · studio"), its groups (named "API · studio") and its sets. **Remote hosts…** in the command palette lists a host's sessions to open one, and starts new ones there (n). The browser's keys: ↑ ↓ move, ← → go between hosts and sessions, return shows a session, r connects a host now, n starts a new session on it, and c copies your fingerprint.
- **CLI:**

  ```sh
  acmd remote browse studio          # its sessions, with their ids
  acmd remote attach studio <id>     # attach this terminal; Ctrl+] detaches
  ```

**Notifications** follow you: a host shows each notification on the machine you're using, as `notify.route` says (`one`, the default, or `all`). Each paired machine counts as one client there, active while you use any of its apps, and passes the notification on to its app you're using. A change you make from a machine is recorded on the host with the app that made it. Mute is each app's own: muting a host's session or group in your app keeps it quiet there, and the host and its other clients don't know. With `notify.route = "one"`, a notification your app mutes isn't shown anywhere else.

**Terminal size.** A session's terminal has one size on the host, however many windows show it, on however many machines. The window you're using sets it: the one you last opened it in, switched to, typed, clicked or scrolled in. Close that window, and the one you used before takes the size back. Resizing another window doesn't change the size, and that window shows the terminal laid out for the one in use until you switch to it. What a terminal sends by itself doesn't count: its answers to the program's questions, and the mouse passing over it. A pane that reconnects by itself doesn't take the size either.

A host's sessions show with "↗ studio". While the host can't be reached, their rows are greyed and reconnect by themselves. A change you make to one (renaming, archiving, moving it between the host's groups) is made on the host, so every client of the host sees the same tree. A host's sessions stay in its own groups and sets: they can't be moved into this Mac's.

**Disconnecting a host.** To stop using a host for a while without removing it, choose **Disconnect**: in Settings → Remote → Known hosts, in the host's menu, or in the Remote Hosts browser. On the command line, run `acmd remote disconnect studio`. The connection closes, and nothing tries to connect until you choose **Connect** in either place, or run `acmd remote connect studio`. It stays disconnected across restarts, hosts listed in config.toml too.

While it's disconnected:

- Its sessions stay in the sidebar, greyed with "disconnected", and keep running on the host.
- Opening one shows "studio is disconnected. Click to connect it" in its pane. A pane that was already open waits, and carries on once you connect.
- Anything else that needs the host is refused with `studio is disconnected: connect it first` (exit 15). That includes browsing it, starting a session there, and `acmd --host studio`.

This Mac keeps a host's sessions in memory only. After this Mac's daemon restarts, a disconnected host's sessions show again once you connect it.

Once a known host exists, the sidebar has a filter next to "Sessions": All, Local (the sessions that run on this Mac, Remote ones included), Remote (every host's sessions), or one host's sessions.

To start a new session on the host from the client: ⇧⌘N, then choose the host on its **Where** line, which lists This Mac and every known host (tab changes it), and a folder from the host's own folders. The palette's **Session on studio…**, and **New Session on studio…** in the Remote Hosts browser, open ⇧⌘N with the host already chosen. Or `acmd new --on studio --dir ~/code/app`.

## A headless host

A machine with no screen, or one you only reach from another, can be a host: a Linux server, a WSL2 install, or a Mac with no one at it. It runs acmd on its own, without the app, and its daemon runs from boot (from login on a Mac).

1. **Install acmd** on the host, over SSH:

   ```sh
   brew install brettmostert/tap/acmd
   acmd init
   ```

   `acmd init` adds the Claude Code hooks and installs the service: a systemd user unit on Linux and WSL2, with lingering on, so the daemon starts at boot with no one logged in, and a launchd agent on macOS, which starts at login (turn on automatic login for a Mac with no one at it). Check it with `acmd service status`. If lingering couldn't be turned on, it says to run `sudo loginctl enable-linger $USER`. WSL2 needs systemd turned on first: add `[boot]` and `systemd=true` to `/etc/wsl.conf`, then run `wsl --shutdown` from Windows.

2. **Sign in to Claude** on the host, as you would on any machine (run `claude` once).

3. **Turn Hosting on, on all interfaces**, and note the host's fingerprint:

   ```sh
   acmd config set remote.host.listen all
   acmd remote hosting on
   acmd remote status
   acmd remote identity
   ```

4. **On the client, add the host**, with the host's address and fingerprint:

   ```sh
   acmd remote add server server.local:7433 --fingerprint SHA256:…
   ```

   Or in the app: Settings → Remote → Known hosts → **Add Host…**.

5. **On the host, approve the client**, checking that its fingerprint is the one the client showed:

   ```sh
   acmd remote requests
   acmd remote requests approve <id> --name laptop
   ```

The host's sessions then show on the client, and you start new ones there with `acmd new --on server`, or ⇧⌘N in the app. The daemon keeps running across reboots, so Hosting and scheduled jobs do too. Upgrade with `brew upgrade acmd`: sessions keep running, and within a minute the daemon restarts on the new version by itself.

## Windows

On Windows, acmd only connects to hosts. It runs no sessions of its own, and Hosting isn't there: the host is a Mac or a Linux machine. WSL2 is Linux, and uses brew.

1. Install acmd with [Scoop](https://scoop.sh), in PowerShell or Windows Terminal:

   ```powershell
   scoop bucket add brettmostert https://github.com/brettmostert/scoop-bucket
   scoop install acmd
   ```

   The install runs `acmd init`. It sets up acmd's settings, and a logon task that starts the daemon hidden each time you log on.

2. Add the host, by one of two ways:

   - **Over Tailscale**, from anywhere, with nothing to copy or approve. On the host, turn on Tailscale and Hosting, and sign in (see [Turn it on](#turn-it-on)). Then on Windows:

     ```powershell
     acmd remote tailscale on              # prints a link: sign in there, as the same Tailscale account as the host
     acmd remote tailscale peers           # your acmds on the tailnet, such as acmd-studio
     acmd remote tailscale add acmd-studio # adds it as "studio"
     ```

     The host lets Windows in without a request, with the `act` scope. If `peers` doesn't list the host, run `acmd remote tailscale` on both machines: each must be running, and signed in as the same user.

   - **On a local network**, with the fingerprint the host shows (`acmd remote identity` on the host):

     ```powershell
     acmd remote add studio studio.local:7433 --fingerprint SHA256:...
     ```

     Then, on the host, approve the request (step 3 of the [quick start](#3-on-the-host-approve-the-request)).

3. Use the host's sessions, in the terminal UI or on the command line.

   - **The terminal UI.** Run `acmd`, or `acmd --terminal`: on Windows, both open it. It lists the host's sessions, grouped as on the host, with what's waiting. Enter attaches to one, and Ctrl+] detaches. `T` shows Tailscale: `o` turns it on or off, `c` copies the link to sign in at, and Enter adds the acmd you've moved to as a host. The bottom line shows the keys, and `q` quits.
   - **The command line.** `acmd list` shows the sessions, `acmd attach <id>` attaches this terminal to one (Ctrl+] detaches), `acmd new --on studio` starts one on the host, `acmd inbox` answers what's waiting, and `acmd watch` shows notices as they come.

`scoop update acmd` upgrades acmd and restarts the daemon. Keep the host and Windows on the same release.

What Windows can't do, and why:

- **Run sessions.** That needs a pseudo-terminal host on Windows (ConPTY), and it isn't planned: the daemon is client-only by choice. `acmd new` without `--on` answers `not_supported`.
- **Jobs, hooks, speech, the editor and waking.** They all go with sessions on the same machine.

acmd's files are in `%LOCALAPPDATA%\agent-command`: state at the top, `config\` and the daemon's socket, `run\daemon.sock`. The folder's access list lets only you in, which is what keeps other users off the socket: AF_UNIX on Windows has no peer credentials. `acmd service status` shows the logon task, and `acmd doctor` checks the folder.

## Over the internet with Tailscale

The simplest way to reach your own machines from anywhere. acmd has [Tailscale](https://tailscale.com) built in: it joins your tailnet as a node of its own, named `acmd-` and the machine's name (`acmd-studio`). There's nothing else to install, no port to open, and the Tailscale app, if you have it, isn't used. Hosting can stay on **Localhost**: the tailnet reaches acmd's node, not the machine's network.

What you get, once each machine has signed in:

- **Your machines find each other.** A client lists your other acmds on the tailnet, and adds one as a known host in one step, with no fingerprint to copy. The fingerprint is pinned the first time it connects, through the tailnet.
- **Your machines get in without a request.** A host lets in a client signed in as the same Tailscale user, and gives it the `act` scope. Anyone else on the tailnet (another user, a tagged node, a machine shared with you) leaves a request, as on a local network. A client you revoke stays out until you approve it again.
- **acmd's mutual TLS still runs inside the tailnet.** Tailscale carries the connection, encrypted with WireGuard, and each side still checks the other's fingerprint.

### What you need

- **A Tailscale account.** The free plan is enough. Each account has a tailnet of its own; an organization's accounts share theirs.
- **The same Tailscale account on every machine.** Only machines signed in as the same user are found, and let in without a request.
- **To sign in once on each machine**, in a browser. Each acmd node signs in by itself, even on a machine whose Tailscale app is signed in already. There's no way round it: every Tailscale node must be signed in, or have an auth key.
- **Key expiry.** A node's key expires after 180 days, and it must sign in again. To keep it signed in, turn **key expiry** off for each acmd node in the [Tailscale admin console](https://login.tailscale.com/admin/machines) (its menu, **Disable key expiry**).
- **The tailnet's policy must let your acmds reach port 7433 on each other.** The default policy lets your own machines reach each other. If you've written your own, allow it.

### Turn it on

On each machine, in the app: Settings → Remote → **Tailscale**, then **Sign In…**, and sign in in the browser. On the command line, or on Windows:

```sh
acmd remote tailscale on
```

It prints the link to sign in at, and waits for you to. `acmd remote tailscale` shows where it stands, and the link again. The terminal UI (`acmd --terminal`) shows it too: press `T`, and `c` copies the link.

On the host, turn Hosting on as well (`acmd remote hosting on`). It listens on the tailnet, at port 7433, as well as where it listens already.

### Add a host

In the app: Settings → Remote → **Tailscale** lists your acmds on the tailnet. Click **Add** beside one. On the command line:

```sh
acmd remote tailscale peers           # your acmds on the tailnet
acmd remote tailscale add acmd-studio # adds it as "studio"; --name chooses another
```

In the terminal UI, press `T`, move to it, and press Enter. The host shows in the known hosts with "over Tailscale". Its sessions show in the sidebar, as with any host, and there's nothing to approve on the host.

### Good to know

- **Windows** joins the tailnet too: its acmd connects to hosts over it, with `acmd remote tailscale` and the terminal UI. It doesn't host. [Windows](#windows) has the steps.
- **Turning it off** (`acmd remote tailscale off`) keeps the node signed in, for next time. **Signing out** (`acmd remote tailscale logout`, or **Sign Out…**) removes it from the tailnet: it must sign in again.
- **The node's state** is in `~/.local/state/agent-command/tsnet/`. Its logs stay on this machine: acmd turns off Tailscale's log upload. Set `ACMD_TAILSCALE_LOG=1` in the daemon's environment for its detailed logs in the daemon log.
- **A name of your own** (`remote.tailscale.hostname`) must still start with `acmd-` for your other machines to find it.
- **Headscale.** Set `remote.tailscale.control_url` to your own coordination server.
- **The size.** Tailscale makes acmd about 17 MB larger.

## Over the internet with Cloudflare Tunnel

To reach a host that isn't on your network, don't open a port on your router. A [Cloudflare Tunnel](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/) carries the connection instead: `cloudflared` on the host makes an outgoing connection to Cloudflare, and `cloudflared` on the client reaches it through a hostname on your domain. Hosting stays on **Localhost**, so nothing listens on the network.

You need a domain on Cloudflare, and `cloudflared` on both Macs (`brew install cloudflared`).

acmd's own mutual TLS still runs end to end, inside the tunnel. Cloudflare passes the bytes along, but only sees them encrypted, and can't pretend to be either Mac: the client still checks the host's fingerprint, and the host still checks the client's.

### On the host

Keep Hosting on Localhost (the default), and check the port it's listening on with `acmd remote status`.

1. Log in, and create a named tunnel. `create` prints the tunnel's UUID and where it saved the tunnel's credentials file:

   ```sh
   cloudflared tunnel login
   cloudflared tunnel create acmd
   ```

2. Write a config file for it, such as `~/.cloudflared/acmd.yml`, with the UUID and credentials file from the last step and the port from `acmd remote status`:

   ```yaml
   tunnel: <tunnel UUID>
   credentials-file: /Users/you/.cloudflared/<tunnel UUID>.json

   ingress:
     - hostname: acmd.example.com
       service: tcp://localhost:7433
     - service: http_status:404
   ```

   The last rule is the catch-all every config needs. `cloudflared tunnel --config ~/.cloudflared/acmd.yml ingress validate` checks the file.

3. Point the hostname at the tunnel, and run it:

   ```sh
   cloudflared tunnel route dns acmd acmd.example.com
   cloudflared tunnel --config ~/.cloudflared/acmd.yml run acmd
   ```

   The tunnel must keep running for clients to connect. Cloudflare's docs explain [running it as a service](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/do-more-with-tunnels/local-management/as-a-service/).

**Use a port of your own for the tunnel.** With the default settings, when port 7433 is taken, Hosting falls back to another port, and the ingress rule would then point at the wrong one. Choose a port and turn the fallback off (in the app, saving a port other than 7433 does both), so Hosting stops with an error instead of moving:

```sh
acmd config set remote.host.port 7433
acmd config set remote.host.port_fallback off
```

Either way, `acmd remote status` shows the port Hosting really listens on, and that's the one the ingress rule needs.

**Add a Cloudflare Access policy.** Protect `acmd.example.com` with a [Cloudflare Access](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/non-http/cloudflared-authentication/arbitrary-tcp/) self-hosted application and a policy that lets only you in. Then only people who sign in can reach Hosting at all, before acmd's own checks. `cloudflared access tcp` on the client opens a browser to sign in.

### On the client

1. Run `cloudflared access tcp`, which listens on a local port and carries what it gets through the tunnel. Any free port works. Leave it running:

   ```sh
   cloudflared access tcp --hostname acmd.example.com --url localhost:17433
   ```

2. Add the host at that local address, with the host's fingerprint:

   ```sh
   acmd remote add studio localhost:17433 --fingerprint SHA256:…
   ```

   Or in the app: Settings → Remote → Known hosts → **Add Host…**, with the address `localhost:17433`.

3. Approve the request on the host, as in [step 3](#3-on-the-host-approve-the-request) of the quick start. From then on, browse and open the host's sessions as on a local network.

The host shows the client's requests and connections as coming from `127.0.0.1`, since they arrive through `cloudflared`. Check a request by its fingerprint, not its address.

## A host's web UI over SSH

You don't need this to use a host's sessions: add the host, and the web UI here shows them with yours. It's for a machine that has no acmd, or when you want the host's own web UI. Turn it on there, then tunnel to it:

```sh
ssh studio acmd web on
ssh -L 7434:localhost:7434 studio     # leave it open
```

Then open `http://localhost:7434`. If that port is taken here, use another one, such as `ssh -L 7500:localhost:7434 studio`, and open `http://localhost:7500`. Sign in to SSH as the account acmd runs as: the web UI refuses any other. It never listens on the network, so there's no port to open.

## Using your own certs

acmd's own identity is fine for most uses. To use certs of your own, for example to manage them with your other keys, make a cert and key in PEM files. acmd accepts Ed25519, ECDSA P-256 and RSA keys of 2048 bits or more, in PKCS #8, PKCS #1 or SEC 1 form. The key must not have a passphrase, since the daemon starts unattended, and others must not be able to read it.

Ed25519, with OpenSSL 3 (`brew install openssl`; the `openssl` that comes with macOS is LibreSSL, which can't make Ed25519 keys):

```sh
openssl req -x509 -newkey ed25519 -nodes -days 3650 \
  -subj "/CN=studio-mac" -keyout host-key.pem -out host.pem
chmod 600 host-key.pem
```

ECDSA P-256, which the `openssl` that comes with macOS can make too:

```sh
openssl req -x509 -newkey ec -pkeyopt ec_paramgen_curve:P-256 \
  -pkeyopt ec_param_enc:named_curve -nodes -days 3650 \
  -subj "/CN=laptop" -keyout client-key.pem -out client.pem
chmod 600 client-key.pem
```

The CN is the name the other machine sees first, such as in a pending request. Keep `-pkeyopt ec_param_enc:named_curve`: without it, LibreSSL writes the curve out in full, and acmd refuses the cert.

The host role and the client role are set separately, so a Mac can show one cert as a host and another as a client:

- **App:** Settings → Remote → Identity. **Choose your own…** next to Hosting cert or Client cert asks for the cert file, then its key. **Use acmd's identity** goes back.
- **CLI:**

  ```sh
  acmd remote cert host ~/certs/host.pem ~/certs/host-key.pem
  acmd remote cert client ~/certs/client.pem ~/certs/client-key.pem
  acmd remote cert client --default     # acmd's own identity again
  ```

- **config.toml:** `cert` and `key` under `[remote.host]` or `[remote.client]`. Set both or neither.

Both ways check that the cert and key belong together, and that the key isn't readable by others, before anything is saved. `acmd doctor` checks them again.

To get the fingerprint to share, run `acmd remote identity` (it shows each role's fingerprint when they differ), or copy it in Settings → Remote → Identity. You can also give the other side the cert file itself: `acmd remote add --cert` and `acmd remote authorize <cert-file>` read the fingerprint from it. To work it out from the cert with OpenSSL:

```sh
openssl x509 -in host.pem -outform der | openssl dgst -sha256 -binary | base64 | tr -d '='
```

and put `SHA256:` in front.

A new cert has a new fingerprint. After you change one, clients must pin the host's new fingerprint (`acmd remote edit <host> --fingerprint …`), and hosts must authorize the client's new one.

## Ports

- Hosting's port is **7433** unless you choose another (`remote.host.port`, or **Port** in Settings → Remote → Hosting).
- **Use another port if this one is taken** (`port_fallback`, on by default): when the port is in use, Hosting listens on another free one instead of failing. It tries the port it fell back to last time first, so clients usually find it in the same place. `acmd remote status` and the app's status line show the port in use, as "listening on 127.0.0.1:59427 (port 7433 was taken)". Clients pin the address, so a moved port means editing the host's address on each client (`acmd remote edit <host> --address …`).
- **A port of your own fails when it's taken:** with the fallback off, Hosting doesn't start, and its status names the port: "port 7433 is in use, so Hosting can't start: free it, choose another port, or turn on port_fallback". `acmd remote hosting on` exits with code 8. In the app, saving a port other than 7433 turns the fallback off; the checkbox turns it back on. After you free the port, turn Hosting off and on again.
- The port the fallback picked is remembered in acmd's database (`~/.local/state/agent-command/state.db`).

## What clients can do, and security

**What a client gets.** An authorized client gets the whole host (Direct Connect), in the app, with `acmd remote` and with `acmd --host`: every session, group, set and scheduled job, as the host has them. What it can do there is its scope (below); what belongs to the host's own machine (speech, waking, hooks, opening an editor) it never can. The Remote switch on a session doesn't limit any of this: it marks the session as shared. Approve only your own machines, and revoke a pairing you no longer trust (`acmd remote clients`, then `acmd remote revoke`).

**What each client may do** is its scope, shown by `acmd remote clients` and changed with `acmd remote scope <client> read|act|admin` or in its menu under Settings → Remote: `read` lists and reads everything, follows changes, and reads screens, transcripts and what changed in a session's folder (its diffs); `act` also starts, attaches to and types into sessions, answers the Inbox, renames, archives and moves (what a newly approved client gets); `admin` also changes settings and Hosting, approves clients, purges, and sets what runs. Clients paired before scopes existed, and ones `config.toml` lists without a `scope`, are `admin`, so they keep what they could do. A call a client's scope doesn't allow fails with `permission_denied`, naming the command that raises it. But a client has full control of the Remote sessions it sees: it can type in them (including answering permission prompts), read their screens, transcripts and Inbox messages, rename them, finish and end them. It can also start new sessions on the host, including terminals, in any folder your account can reach, and list and make folders to do it. Each new one is Remote.

So authorizing a client is like giving it your account on the host. Only authorize machines you control, and check the fingerprint in a request matches the one the client shows before you approve it.

**Why localhost is the default.** Hosting is off until you turn it on, and then it listens on `127.0.0.1` only, so nothing on the network can reach it until you choose **All interfaces** or set up a tunnel. Even when it's reachable, a client must show a cert whose fingerprint you authorized; anyone else only leaves a request.

**Revoking a client.** Settings → Remote → Authorized clients → **Revoke…**, or `acmd remote revoke <name|fingerprint>`. Its connections are dropped at once, and it can't get back in. If it tries again, it leaves a new request, which you can deny. **Drop Connections** (`acmd remote drop <name|fingerprint>`) only drops its connections: it stays authorized and can reconnect.

**Regenerating the identity.** If a Mac's key may have leaked, make a new identity: Settings → Remote → Identity → **Regenerate…**, or `acmd remote identity --regenerate`. Every host and client that trusts this Mac must then trust its new fingerprint. A cert of your own isn't changed by this: replace it with `acmd remote cert`.

**Logs.** The daemon log, `~/.local/state/agent-command/daemon.log`, has a line, starting `remote:`, for each Hosting start and stop, each client that connects or disconnects (with its name, fingerprint and address), each unknown client's request, and each refused handshake. On a client, lines start `remote host <name>:`.

**Turning a session local** (`acmd remote off`, or **Turn Remote Off**) drops the clients attached to it at once. Turning Hosting off drops every connection.

## Writing a client

What a client can call is in the op catalog, `internal/catalog/testdata/catalog.schema.json` in the source: each op as JSON Schema, with its scope.

- **Connecting.** A connection starts with a hello in each direction: send `{"op": "hello", "data": {"proto_min": 1, "proto_max": 1, "version": "…"}}`. The daemon answers with the protocol version you both speak (`proto`), its own range, and its `ops`: decide what to offer from `ops` and the fields you get, never from version numbers. With no version in common, it answers `proto_unsupported`, saying whether to update acmd or the client. The Remote API's hello works the same way.
- **Errors.** Every failed call answers with a `code` and a message, on the local socket and over Remote alike: `not_found`, `invalid`, `bad_request`, `conflict`, `permission_denied`, `forbidden`, `not_running`, `not_supported`, `host_unreachable`, `unknown_op`, `proto_unsupported`, `exists`, `not_folder`, or `internal` for anything else. The catalog's `errors` lists them with what each means. Decide from the code; the message is for people, and can change.
- **Entities.** Every session, group, set and workspace says its `type`, and where it sits: its `parent` (a set, else a group), its `host`. Groups and sessions also carry `workspace_id`, the workspace they're in; a group's `parent` stays its parent group. A type you don't know comes in the snapshot's `others` list and as events of its own type: keep it, and draw what's inside it under its nearest ancestor of a type you know (no such ancestor: its host's top level), so a new kind of container never hides sessions.
- **Naming things on a host.** Ids are unique only within their host: every host's default workspace is `local`, like this machine's. So everything from a host carries its `host` (the name you gave it here), and an op on it names the host as well as the id. A mutation lists its `targets` as `[{"host": "studio", "id": "…"}]` (no `host` for this machine), and its group, set or neighbor is on its `host`; Inbox items are `items: [{host, id}]`, and an answer, a screen read or a resume names the host the same way. A bulk change (archive, rename, Remote and so on) may mix machines: this machine's daemon splits it, and each result names its host. A move or join stays within one host.
- **Saving a form.** A job (`job.save`), the settings (`config.set`, one version per setting) and a known host (`remote.hosts.edit`) come with a `version`. Send back the one you loaded, and a save is refused with `conflict` when the thing changed since, on another client or by hand in `config.toml`: reload it, keep the user's changes, and save again. A save with no version applies whatever is there. Quick actions (rename, colour, move, read, dismiss, archive) carry none: the last one wins, and every client sees it through the event stream.
- **Lists.** `inbox`, `job.runs` and `session.list` answer a page: `{"items": […], "next_cursor": "…"}`, newest first, 100 items unless you send a `limit` (up to 500). Send `cursor` with the `next_cursor` you got for the next page; it's `""` on the last. A cursor is opaque: send back the one a list gave you.
- **Terminals.** `session.attach` takes `{"id": …, "mode": "stream"}`. `stream`, the terminal's own bytes for a client with an emulator, is the only mode now, and the one you get with no `mode`. Any other mode is refused with `not_supported` before the stream opens, so a client can ask for a newer mode and fall back to `stream`. Locally, `acmd host attach --mode` does the same. The terminal takes a pane's size when it attaches with one, or when the pane sends the user's input: keys, a paste, a click or a scroll, or a focus-in report (`ESC[I`). Its resizes count only while it's the active pane, or when no pane is. When the active pane detaches, the pane that was active before it takes over. The host turns focus reporting on in every pane (`ESC[?1004h`, after the replay), and keeps it on; focus reports reach the program only if it asked for them. A terminal's answers to the program's questions (such as `ESC[?62c` or `ESC[6;16;8t`) and mouse moves with no button held don't take the size, and reach the program only from the active pane, so it gets one answer to each question. A client turns focus reporting off when it detaches. Attach with rows and cols 0, then send a resize, to attach without taking the size. Planned: a `rendered` mode for clients with no terminal emulator (a phone app, a first Windows client). The host would send the screen as cells (each cell's text, colors and attributes, and the cursor), then only the cells that change. A client asks for it the same way, so adding it won't change the protocol.
- **Retries.** The ops that create something (`new`, `remote.new`, `job.save`, `job.run`, and the `group.create` mutation) are marked `retryable` in the catalog. Send one with a `request_id` (any unique string, such as a UUID) beside `op`, and a retry with the same id within 10 minutes gets the first result back instead of starting a second session, even if the daemon restarted in between. A call that failed isn't kept: retrying it tries again.

## CLI reference

Every command is under `acmd remote`, except `acmd new --remote` and `acmd new --on`. `acmd remote <command> --help` has the details.

On the host:

| Command | What it does |
|---|---|
| `hosting on\|off [--json]` | Turns Hosting on or off. Off drops every connection. |
| `status [--json]` | Hosting: on or off, its address and port, its fingerprint, and its clients. |
| `on <session>...` / `off <session>...` | Makes sessions Remote, or local again (dropping their clients). |
| `sessions [--json]` | The Remote sessions, whether Hosting is on, and how many clients are attached to each. |
| `requests [--json]` | Clients waiting for approval. |
| `requests approve <id> [--name N]` / `requests deny <id>` | Authorizes a request's client, or drops the request. |
| `authorize <cert-file\|fingerprint> [--name N]` | Lets a client in, before or after it asks. |
| `clients [--json]` | The authorized clients, and who's connected. |
| `rename <name\|fingerprint> <new-name>` | Renames an authorized client. It stays connected. |
| `revoke <name\|fingerprint>` | Stops a client connecting, and drops it now. |
| `drop <name\|fingerprint\|connection>` | Drops a client's connections. It stays authorized. |
| `acmd new --remote` / `--no-remote` | Starts a session as Remote or local. Without either, `new_sessions_remote` decides. |

On the client:

| Command | What it does |
|---|---|
| `add <name> <host:port> (--fingerprint SHA256:…\|--cert file)` | Adds a known host, and shows this Mac's fingerprint for the host to authorize. |
| `edit <name> [--name N] [--address host:port] [--fingerprint …\|--cert file]` | Changes a known host. Its sessions here are named by its new name. |
| `remove <name> [-y]` | Forgets a host: its sessions go from here. They keep running on the host. |
| `list [--json]` | The known hosts, each one's state, and how many of its sessions are here. |
| `connect <name>` | Connects now (a disconnected host too), waits up to 15 seconds, and exits with the code for how it went. |
| `disconnect <name>` | Closes the connection, and nothing connects it until `connect`, across restarts too. Its sessions stay here. |
| `browse <host> [--json]` | The host's sessions, numbered, the most recently active first. |
| `attach <host> <#\|id\|name>` (or `open`) | Attaches this terminal to one of them. Ctrl+] detaches. |
| `acmd new --on <host> [--dir D] [--harness H] [--name N] [--prompt P] [--group G]` | Starts a session on the host (in its home, without `--dir`): it shows here in the host's tree. |

On either:

| Command | What it does |
|---|---|
| `tailscale [status] [--json]` | acmd's Tailscale node: on or off, signed in as whom, and the link to sign in at. |
| `tailscale on [--no-wait]` / `tailscale off` | Turns the node on (printing the link to sign in at, and waiting up to two minutes for you to), or off. |
| `tailscale logout [-y]` | Signs the node out of the tailnet. |
| `tailscale peers [--json]` | Your other acmds on the tailnet, signed in as you, and which are added here. |
| `tailscale add <peer> [--name N]` | Adds one of them as a known host, with its fingerprint pinned through the tailnet. |
| `identity [--json] [--regenerate [-y]]` | This Mac's fingerprints and certs, for each role. `--regenerate` makes a new identity. |
| `cert host\|client (<cert-file> <key-file> \| --default)` | Uses your own cert and key for a role, or acmd's identity again. |

A session on a host is named by its id on the host, as `browse` shows it: never its name or its place in a list. `acmd list` shows where each session runs: `↗ studio` for one added from a host.

**Resuming a host's sessions.** The app's Resume session window, and `acmd list --resumable`, list what can be resumed here and on each host: its stopped and archived sessions, and the Claude and Antigravity sessions it has that acmd never ran. Each host is asked at once; one that doesn't answer in 5 seconds is named (`studio didn't answer`), and the rest is listed. Pick **Where** in the window (All, Local, Remote or a host), or `--on` on the command line. Resuming one runs it on its host, and it shows here in the host's tree. From a terminal, `acmd resume <agent id>` finds it wherever it is. On Windows the list has only the hosts' sessions.

On the wire, `session.list` takes `{"filter": {"on": ["studio"], "resumable": true, "harness": ["Work"]}}` (also `group`, `workspace`, `status` and `archived`; `on` is `local`, `remote` or host names), and `remote.new` takes `resume` with an agent session id, which resumes it on the host. A session that acmd never ran has no `id`, only its `claude_session_id`. Every session carries `harness_name`, as its own machine has it.

**Exit codes**, when a Remote host can't be used (also in `acmd --help`, with the others, and in the README):

| Code | Meaning |
|---|---|
| 3 | Unreachable: no answer from its address, or the connection dropped. |
| 4 | Waiting for approval: the host's user hasn't approved this machine yet. |
| 5 | Unauthorized: the host refused this machine. |
| 6 | Fingerprint mismatch: the host isn't showing the fingerprint you pinned. |
| 7 | Version mismatch: the two acmds speak different protocol versions. |
| 8 | Port taken: Hosting is on, but can't listen on its port (`acmd remote hosting on`). |
| 15 | Disconnected: you disconnected the host (`acmd remote connect <host>`). |
| 1 | Any other failure. |

## Troubleshooting

`acmd remote list` on a client, and `acmd remote status` on a host, show where things stand. `acmd doctor` checks the identities, warns about Remote sessions while Hosting is off, and about hosts that need someone to act.

**Fingerprint mismatch** (exit 6). The host showed a different fingerprint from the one you pinned, and the client won't connect, or try again, until you act. If you know why it changed (the host regenerated its identity, or switched to its own cert), check the new fingerprint with the host's `acmd remote identity`, then pin it:

```sh
acmd remote edit studio --fingerprint SHA256:…
```

If you don't know why, don't connect: something else may be answering at that address.

**Waiting for approval** (exit 4). The host has this Mac's request, but no one has approved it. On the host, approve it in Settings → Remote → Pending requests or with `acmd remote requests approve <id>`. A client the host revoked, or whose request was denied, waits for approval again when it next tries. **Unauthorized** (exit 5) means the host turned this Mac away without keeping a request, which happens when too many unknown clients asked at once; authorize it on the host with `acmd remote authorize <fingerprint>`.

**Version mismatch** (exit 7). The two Macs run acmd versions that speak different protocols. Upgrade acmd on both: `brew upgrade acmd`, or on a Mac with the app, `brew upgrade agent-command` and then open the app, which upgrades acmd. A host only says this once it has authorized the client: until then, a client of another version just waits for approval.

**Port taken** (exit 8). Something else is listening on Hosting's port. Free it, choose another port, or turn on **Use another port if this one is taken** (`acmd config set remote.host.port_fallback on`), then turn Hosting off and on. See [Ports](#ports).

**A session is Remote, but Hosting is off.** No client can reach it. The app's status bar warns about it, with **Turn On Hosting**, and so does `acmd doctor`. Turn Hosting on, or make the session local with `acmd remote off <session>`.

**The host is unreachable** (exit 3). The client keeps trying, waiting longer each time up to 30 seconds; `acmd remote connect <host>` tries now. Check that:

- the host is awake, and its daemon is running (`acmd remote status` there),
- Hosting is on, and listening on **All interfaces** for a client on another machine,
- the address and port match the host's status, which shows a fallback port if 7433 was taken,
- the host's firewall lets the connection in.

**Over Tailscale.** `acmd remote tailscale` on each machine shows whether its node is on and signed in, and as whom. A host must be signed in as the same Tailscale user as the client to be listed, and its Hosting must be on to be added ("is Hosting on there?"). A client that the host says is waiting for approval is signed in as another user, or was revoked there: approve it on the host. If a node signed out by itself, its key expired: sign in again, and turn key expiry off for it.

**Through a tunnel.** If the client says unreachable, check that `cloudflared access tcp` is still running on the client, and at the address the host was added with (`localhost:17433`). On the host, check that the tunnel is running and that its ingress rule points at the port `acmd remote status` shows. With an Access policy, `cloudflared access tcp` needs you to sign in in a browser; its output says if it's waiting. A fingerprint mismatch through a tunnel means the address leads somewhere other than the host you pinned.

## Configuration reference

The settings are in `~/.config/agent-command/config.toml`. The daemon is the only thing that writes it, and keeps your comments: the app, `acmd config set` and a client connected over Remote all change it through the daemon. Editing it by hand works too, and applies straight away. A hand edit with a mistake leaves the last good settings in effect: the app and `acmd config show` name the line, and changes wait until it's fixed.

Authorized clients and known hosts that you add in the app or with `acmd` are kept in acmd's database (`state.db`), not in config.toml. Ones you list in config.toml still count, read-only: the app marks them "Set in config.toml", and you remove them by editing the file. Upgrading moves the entries config.toml had into the database once, after copying the file to `config.toml.before-state-db`.

A client connected over Remote can read and change a host's settings (the app's **Settings for** picker, on the Claude, Antigravity and Notifications pages), but not its device settings: the editor and speech belong to whoever sits at the host.

```toml
[remote]
new_sessions_remote = false

[remote.host]
enabled = false
listen = "localhost"
port = 7433
port_fallback = true
cert = ""
key = ""

[remote.client]
cert = ""
key = ""

[remote.tailscale]
enabled = false
hostname = ""      # "acmd-" and this machine's name
control_url = ""   # Tailscale's; or your Headscale server

[[remote.authorized_clients]]
name = "laptop"
fingerprint = "SHA256:…"

[[remote.hosts]]
name = "studio"
address = "studio-mac.local:7433"
fingerprint = "SHA256:…"   # or cert = "/path/to/host.pem"
```

| Key | Default | What it is |
|---|---|---|
| `remote.new_sessions_remote` | `false` | Whether a new session is Remote, for ⌘N, ⌘T and `acmd new` (without `--remote` or `--no-remote`). It's where ⇧⌘N's Remote checkbox starts, and ⌘T's when ⌘T asks for a folder. Set with **Start new sessions as Remote** or `acmd config set`. |
| `remote.host.enabled` | `false` | Hosting on or off. `acmd remote hosting on\|off`. |
| `remote.host.listen` | `"localhost"` | Where Hosting listens: `"localhost"` (127.0.0.1) or `"all"` (every interface). |
| `remote.host.port` | `7433` | Hosting's port, from 1 to 65535. |
| `remote.host.port_fallback` | `true` | When the port is taken, listen on another free one instead of failing. |
| `remote.host.cert`, `remote.host.key` | `""` | Your own cert and key for Hosting. Empty is acmd's identity. Set both or neither, with `acmd remote cert host`. |
| `remote.client.cert`, `remote.client.key` | `""` | Your own cert and key for connecting to hosts. Empty is acmd's identity. `acmd remote cert client`. |
| `remote.tailscale.enabled` | `false` | acmd's own Tailscale node on or off. `acmd remote tailscale on\|off`. |
| `remote.tailscale.hostname` | `""` | The node's name on the tailnet. Empty is `acmd-` and this machine's name. Keep the `acmd-` start, so your other machines find it. |
| `remote.tailscale.control_url` | `""` | The coordination server. Empty is Tailscale's; set it for a Headscale server of your own. |
| `[[remote.authorized_clients]]` | none | On a host, clients allowed in that you list yourself: `name`, and `fingerprint` (required). Read-only to acmd; the ones you approve, `authorize`, `rename` and `revoke` are kept in its database. |
| `[[remote.hosts]]` | none | On a client, known hosts you list yourself: `name` (unique), `address` (`host:port`), and `fingerprint` or `cert` (a path to the host's cert, to pin its fingerprint). Read-only to acmd; the ones you `add`, `edit` and `remove` are kept in its database. |

`acmd config show` lists every setting, and `acmd config set` changes one or more at once (`acmd config set remote.host.listen all remote.host.port 7500`).

Other files:

- `~/.config/agent-command/identity/`: acmd's own identity, `cert.pem` and `key.pem` (the key `0600`, the folder `0700`). acmd makes it the first time it's needed: when Hosting starts, a known host is added, or `acmd remote identity` runs.
- `~/.local/state/agent-command/state.db`: the authorized clients and known hosts added through acmd, Hosting's pending requests, and the port the fallback picked.
- `~/.local/state/agent-command/tsnet/`: acmd's Tailscale node, and what keeps it signed in.
