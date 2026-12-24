#!/usr/bin/env bash
# Runs the headless Rune UI audit across every built-in scene and asserts zero
# layout warnings and non-empty semantic trees.
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"

root="$(cd "$(dirname "$0")/.." && pwd)"
desktop_dir="$root/app-desktop"
bin="${ACMD_DESKTOP_BIN:-}"

if [[ -z "$bin" ]]; then
	(cd "$desktop_dir" && cargo build -p acmd-ui --bin agent-command-ui)
	bin="$desktop_dir/target/debug/agent-command-ui"
	if [[ -f "${bin}.exe" ]]; then
		bin="${bin}.exe"
	fi
fi

if [[ ! -x "$bin" ]]; then
	echo "test-desktop-ui: binary not found or not executable: $bin" >&2
	exit 1
fi

tmpdir="$(mktemp -d "${TMPDIR:-/tmp}/acmd-desktop-ui.XXXXXX")"
trap 'rm -rf "$tmpdir"' EXIT

python3 - "$bin" "$tmpdir" <<'PY'
import json, os, subprocess, sys

bin_path, tmpdir = sys.argv[1], sys.argv[2]

scenes = [
    ("demo", ["Sessions", "Inbox"]),
    ("palette", ["Command"]),
    ("palette-move", ["Move"]),
    ("theme", ["Theme"]),
    ("inbox", ["Inbox"]),
    ("popup", ["Reply"]),
    ("changes", ["Changes"]),
    ("changes-strip", ["Changes, collapsed"]),
    ("transcript", ["Transcript"]),
    ("scheduled", ["Scheduled"]),
    ("fanout", ["New Fan-out", "Permission mode", "Start 2 Sessions"]),
    ("harness", ["Edit Claude", "Use Claude", "Other arguments"]),
    ("settings", ["Settings"]),
    ("settings-remote", ["Pending Requests (1)", "Approve…", "Use Sessions", "Make a New Identity…"]),
    ("settings-keyboard", ["Keyboard"]),
    ("remote-browser", ["Remote"]),
    ("onboarding", ["Agent Command"]),
    ("release-notes", ["Release Notes"]),
    ("report", ["Report"]),
    ("new-session", ["New Session", "Group", "Terminal"]),
    ("move", ["Move", "New Group"]),
    ("take-over", ["Take over from"]),
    ("archive", ["Archived", "Old Work", "Descending"]),
    ("workspace", ["New Workspace", "Add Link", "Choose a folder"]),
    ("sidebar", ["marked", "Archive"]),
]

failed = []
for scene, expected_terms in scenes:
    tree_path = os.path.join(tmpdir, f"{scene}.json")
    proc = subprocess.run(
        [bin_path, "--headless", "--scene", scene, "--tree", tree_path],
        capture_output=True,
        text=True,
    )
    if proc.returncode != 0:
        print(f"FAIL {scene:18s}: exit={proc.returncode} stderr={proc.stderr.strip()[:240]}")
        failed.append(scene)
        continue
    if not os.path.isfile(tree_path):
        print(f"FAIL {scene:18s}: no tree json emitted")
        failed.append(scene)
        continue
    data = json.load(open(tree_path))
    warns = data.get("warnings") or []
    elements = data.get("elements") or []
    nodes = len(elements)
    texts = []
    for elem in elements:
        if not isinstance(elem, dict):
            continue
        for key in ("text", "label", "title", "value", "help"):
            v = elem.get(key)
            if isinstance(v, str) and v:
                texts.append(v)
    blob = "\n".join(texts).lower()
    missing = [t for t in expected_terms if t.lower() not in blob]
    ok = (len(warns) == 0) and (nodes > 10) and (len(missing) == 0)
    status = "PASS" if ok else "FAIL"
    print(f"{status} {scene:18s}: nodes={nodes:4d} warnings={len(warns)}")
    if warns:
        for w in warns[:3]:
            print(f"     warning: {w}")
    if missing:
        print(f"     missing expected text: {missing}")
    if not ok:
        failed.append(scene)

if failed:
    print(f"\ntest-desktop-ui: {len(failed)}/{len(scenes)} scenes failed: {', '.join(failed)}", file=sys.stderr)
    sys.exit(1)

print(f"\ntest-desktop-ui: all {len(scenes)} headless scenes passed with 0 warnings.")
PY
