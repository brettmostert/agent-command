#!/usr/bin/env bash
# Runs LLVM source-based coverage for the desktop Rust logic crates
# (acmd-wire, acmd-ipc, acmd-core) and enforces the >= 80% line coverage gate.
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"

root="$(cd "$(dirname "$0")/.." && pwd)"
desktop_dir="$root/app-desktop"
min_cov="${ACMD_DESKTOP_MIN_COV:-80}"

sysroot="$(cd "$desktop_dir" && rustc --print sysroot)"
llvm_bin="$(find "$sysroot/lib/rustlib" -maxdepth 3 -type d -name bin 2>/dev/null | head -n 1 || true)"
if [[ -z "$llvm_bin" || ! -x "$llvm_bin/llvm-profdata" || ! -x "$llvm_bin/llvm-cov" ]]; then
	echo "desktop-coverage: llvm-tools-preview not installed for this Rust toolchain." >&2
	echo "Run: (cd app-desktop && rustup component add llvm-tools-preview)" >&2
	exit 1
fi

tmpdir="$(mktemp -d "${TMPDIR:-/tmp}/acmd-desktop-cov.XXXXXX")"
trap 'rm -rf "$tmpdir"' EXIT

cov_target="$desktop_dir/target/cov"
export CARGO_TARGET_DIR="$cov_target"
export RUSTFLAGS="-C instrument-coverage"
export LLVM_PROFILE_FILE="$tmpdir/acmd-%p-%m.profraw"

crates=(acmd-wire acmd-ipc acmd-core)

# Collect compiled test executables for the gated crates.
bins_file="$tmpdir/bins.txt"
(
	cd "$desktop_dir"
	cargo test --no-run --message-format=json \
		-p acmd-wire -p acmd-ipc -p acmd-core \
		| python3 -c '
import json, sys
for line in sys.stdin:
    try:
        msg = json.loads(line)
    except Exception:
        continue
    if msg.get("reason") == "compiler-artifact" and msg.get("profile", {}).get("test"):
        exe = msg.get("executable")
        if exe:
            print(exe)
' > "$bins_file"
)

# Execute unit tests with coverage instrumentation.
(
	cd "$desktop_dir"
	cargo test -p acmd-wire -p acmd-ipc -p acmd-core
)

"$llvm_bin/llvm-profdata" merge -sparse "$tmpdir"/*.profraw -o "$tmpdir/merged.profdata"

obj_args=()
while IFS= read -r bin; do
	[[ -n "$bin" ]] && obj_args+=(--object "$bin")
done < "$bins_file"

if [[ ${#obj_args[@]} -eq 0 ]]; then
	echo "desktop-coverage: no test binaries found" >&2
	exit 1
fi

"$llvm_bin/llvm-cov" export \
	--instr-profile="$tmpdir/merged.profdata" \
	--ignore-filename-regex='(/\.cargo/|/rustc/|/target/)' \
	"${obj_args[@]}" > "$tmpdir/cov.json"

python3 - "$tmpdir/cov.json" "$desktop_dir/crates" "$min_cov" "${crates[@]}" <<'PY'
import json, os, sys

cov_path, crates_root, min_cov_str = sys.argv[1], os.path.realpath(sys.argv[2]), sys.argv[3]
crates = sys.argv[4:]
min_cov = float(min_cov_str)

data = json.load(open(cov_path))
files = data["data"][0]["files"]

by_crate = {c: {"count": 0, "covered": 0, "files": []} for c in crates}
for f in files:
    fn = os.path.realpath(f["filename"])
    if not fn.startswith(crates_root + os.sep):
        continue
    rel = os.path.relpath(fn, crates_root)
    parts = rel.split(os.sep)
    crate = parts[0]
    if crate not in by_crate:
        continue
    lines = f["summary"]["lines"]
    by_crate[crate]["count"] += lines["count"]
    by_crate[crate]["covered"] += lines["covered"]
    by_crate[crate]["files"].append((rel, lines["covered"], lines["count"], lines["percent"]))

print(f"{'Crate':<16} {'Covered':>8} {'Total':>8} {'Lines %':>9}  Gate (>={min_cov:.0f}%)")
print("-" * 56)
failed = []
for c in crates:
    info = by_crate[c]
    cnt = info["count"]
    cov = info["covered"]
    pct = (100.0 * cov / cnt) if cnt else 0.0
    ok = pct >= min_cov
    status = "PASS" if ok else "FAIL"
    print(f"{c:<16} {cov:>8} {cnt:>8} {pct:>8.2f}%  {status}")
    if not ok:
        failed.append((c, pct))

if failed or os.environ.get("ACMD_DESKTOP_COV_VERBOSE") == "1":
    print("\nPer-file breakdown:")
    for c in crates:
        for rel, cov, cnt, pct in sorted(by_crate[c]["files"], key=lambda x: x[3]):
            marker = "!" if pct < min_cov else " "
            print(f" {marker} {rel:<42} {cov:>5}/{cnt:<5} {pct:>6.2f}%")

if failed:
    sys.exit(1)
PY
