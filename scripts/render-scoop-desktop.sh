#!/usr/bin/env bash
# Renders the Scoop desktop UI manifest, bucket/agent-command.json in brettmostert/scoop-bucket.
#   render-scoop-desktop.sh <version> <sha256 desktop-windows-amd64> <output>
set -euo pipefail

[[ $# -eq 3 ]] || { sed -n '2,3p' "$0" >&2; exit 2; }
version=$1 amd64=$2 out=$3
tmpl="$(dirname "$0")/../packaging/scoop/agent-command.json.tmpl"

[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "invalid version: $version"; exit 1; }
[[ "$amd64" =~ ^[0-9a-f]{64}$ ]] || { echo "invalid sha256: $amd64"; exit 1; }
mkdir -p "$(dirname "$out")"
sed -e "s|{{VERSION}}|${version}|g" -e "s|{{SHA256_DESKTOP_WINDOWS_AMD64}}|${amd64}|" "$tmpl" >"$out"
if grep -q '{{' "$out"; then
	echo "unrendered placeholders left in $out"
	exit 1
fi
jq -e . "$out" >/dev/null || { echo "$out isn't valid JSON"; exit 1; }
echo "rendered $out"
