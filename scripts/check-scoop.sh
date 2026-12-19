#!/usr/bin/env bash
# Renders the Scoop manifests (acmd.json and agent-command.json) with dummy
# values and checks what Scoop reads: valid JSON, architectures, binaries,
# dependencies, shortcuts, and init/uninstall hooks.
set -euo pipefail

dir="$(mktemp -d)"
trap 'rm -rf "$dir"' EXIT
a="$(printf 'a%.0s' {1..64})" b="$(printf 'b%.0s' {1..64})" c="$(printf 'c%.0s' {1..64})"
"$(dirname "$0")/render-scoop.sh" 9.8.7 "$a" "$b" "$dir/acmd.json" >/dev/null
"$(dirname "$0")/render-scoop-desktop.sh" 9.8.7 "$c" "$dir/agent-command.json" >/dev/null
check_file() {
	local file=$1 expr=$2 want=$3 got
	got="$(jq -r "$expr" "$file")"
	[[ "$got" == "$want" ]] || { echo "check-scoop: $file $expr is \"$got\", want \"$want\"" >&2; exit 1; }
}
m="$dir/acmd.json"
check_file "$m" .version 9.8.7
check_file "$m" '.architecture."64bit".url' "https://github.com/brettmostert/homebrew-tap/releases/download/agent-command-v9.8.7/acmd-9.8.7-windows-amd64.zip"
check_file "$m" '.architecture."64bit".hash' "$a"
check_file "$m" '.architecture.arm64.url' "https://github.com/brettmostert/homebrew-tap/releases/download/agent-command-v9.8.7/acmd-9.8.7-windows-arm64.zip"
check_file "$m" '.architecture.arm64.hash' "$b"
check_file "$m" .bin acmd.exe
check_file "$m" .post_install '& "$dir\acmd.exe" init'
check_file "$m" .pre_uninstall '& "$dir\acmd.exe" uninstall --yes'
check_file "$m" .checkver.github https://github.com/brettmostert/agent-command
check_file "$m" '.autoupdate.hash.url' '$baseurl/checksums.txt'

d="$dir/agent-command.json"
check_file "$d" .version 9.8.7
check_file "$d" .depends acmd
check_file "$d" '.architecture."64bit".url' "https://github.com/brettmostert/homebrew-tap/releases/download/agent-command-v9.8.7/agent-command-desktop-9.8.7-windows-amd64.zip"
check_file "$d" '.architecture."64bit".extract_dir' "agent-command-desktop-9.8.7"
check_file "$d" '.architecture."64bit".hash' "$c"
check_file "$d" .bin 'bin\agent-command-ui.exe'
check_file "$d" '.shortcuts[0][0]' 'bin\agent-command-ui.exe'
check_file "$d" '.shortcuts[0][1]' 'Agent Command'
check_file "$d" .checkver.github https://github.com/brettmostert/agent-command
check_file "$d" '.autoupdate.hash.url' '$baseurl/checksums.txt'
echo "check-scoop: acmd.json and agent-command.json render and read as Scoop needs"
