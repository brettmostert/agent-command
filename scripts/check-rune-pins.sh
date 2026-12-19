#!/usr/bin/env bash
# Checks that every anomalyco/rune dependency and [patch.crates-io] entry in
# app-desktop/Cargo.toml pins the exact same commit rev.
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
manifest="${1:-$root/app-desktop/Cargo.toml}"

if [[ ! -f "$manifest" ]]; then
	echo "check-rune-pins: manifest not found: $manifest" >&2
	exit 1
fi

revs="$(grep -E 'git[[:space:]]*=[[:space:]]*"https://github\.com/anomalyco/rune"' "$manifest" \
	| sed -nE 's/.*rev[[:space:]]*=[[:space:]]*"([0-9a-f]{40})".*/\1/p')"

count="$(printf '%s\n' "$revs" | grep -c . || true)"
if [[ "$count" -eq 0 ]]; then
	echo "check-rune-pins: no pinned anomalyco/rune revisions found in $manifest" >&2
	exit 1
fi

# Verify every line referencing anomalyco/rune actually has a 40-char rev.
total_lines="$(grep -cE 'git[[:space:]]*=[[:space:]]*"https://github\.com/anomalyco/rune"' "$manifest" || true)"
if [[ "$count" -ne "$total_lines" ]]; then
	echo "check-rune-pins: every anomalyco/rune entry must pin a 40-char hex rev ($count/$total_lines matched)" >&2
	exit 1
fi

unique="$(printf '%s\n' "$revs" | sort -u)"
unique_count="$(printf '%s\n' "$unique" | wc -l | tr -d ' ')"
if [[ "$unique_count" -ne 1 ]]; then
	echo "check-rune-pins: mismatched anomalyco/rune revisions in $manifest:" >&2
	printf '%s\n' "$unique" >&2
	exit 1
fi

echo "check-rune-pins: ok ($count entries pinned to $unique)"
