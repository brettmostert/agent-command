#!/usr/bin/env bash
# Tries this checkout on your own database and sessions (macOS), in place of
# Homebrew's acmd and the installed app:
#
#   scripts/try-local.sh on [--no-build]   build, swap acmd in, restart, open the new app
#   scripts/try-local.sh off               put Homebrew's acmd back, restart, open the installed app
#   scripts/try-local.sh status            say which acmd is in place
#
# A second daemon can't share your sessions: their hooks report to the
# daemon they started under, and two daemons on one database would both act.
# So this swaps the binary Homebrew's acmd points to, keeping a copy, and
# restarts the daemon service. Sessions keep running across the restart.
# The build is labelled with Homebrew's version, so the agents' hooks (which
# run Homebrew's acmd) don't see a version mismatch.
#
# For tests: ACMD_TRY_BREW_PREFIX (Homebrew's prefix), ACMD_TRY_APP (the
# installed app) and ACMD_TRY_DIST (the build's folder).
set -euo pipefail

root="$(cd "$(dirname "$0")/.." && pwd)"
prefix="${ACMD_TRY_BREW_PREFIX:-$(brew --prefix 2>/dev/null || echo /opt/homebrew)}"
installed_app="${ACMD_TRY_APP:-/Applications/Agent Command.app}"
dist="${ACMD_TRY_DIST:-$root/dist}"
keep="$HOME/Library/Application Support/acmd-try-local"
bundle_id="com.brettmostert.agent-command"
service="com.brettmostert.agent-command.daemon"

die() { echo "try-local: $*" >&2; exit 1; }
say() { echo "try-local: $*"; }

[ "$(uname -s)" = Darwin ] || die "this is for macOS"

link="$prefix/bin/acmd"
[ -e "$link" ] || die "no Homebrew acmd at $link (brew install brettmostert/tap/acmd)"
# The file the link runs, in its Cellar folder (…/Cellar/acmd/<version>/bin).
real="$(readlink -f "$link")"
bin_dir="$(dirname "$real")"
# What's swapped: the file the link runs, and every other copy of acmd beside
# it. Homebrew's formula installs acmd and agent-command as two copies, and
# the link runs acmd. A link between them needs no swap of its own.
names=("$(basename "$real")")
for n in acmd agent-command; do
	if [ "$n" != "${names[0]}" ] && [ -f "$bin_dir/$n" ] && [ ! -L "$bin_dir/$n" ]; then names+=("$n"); fi
done

# A copy kept for another folder is stale: Homebrew has upgraded acmd since,
# so its own is in place again. Forget it.
upgraded=0
if [ -f "$keep/target" ] && [ "$(cat "$keep/target")" != "$bin_dir" ]; then
	rm -rf "$keep"
	upgraded=1
	echo "try-local: Homebrew has upgraded acmd since it was swapped: its own is in place" >&2
fi

# Homebrew's version, from its Cellar folder (…/Cellar/acmd/<version>/bin).
brew_version() {
	if [ -f "$keep/version" ]; then cat "$keep/version"; return; fi
	basename "$(dirname "$bin_dir")"
}

# restart restarts the daemon service, so it runs the acmd now in place.
# Without the service, the daemon stops and the next client starts it.
restart() {
	if launchctl kickstart -k "gui/$(id -u)/$service" >/dev/null 2>&1; then
		say "restarted the daemon"
	else
		"$link" daemon stop >/dev/null 2>&1 || true
		say "stopped the daemon: the app starts it again"
	fi
}

# reopen quits whichever app is running (both have the same id), then opens app.
reopen() {
	local app="$1"
	osascript -e "tell application id \"$bundle_id\" to quit" >/dev/null 2>&1 || true
	for _ in $(seq 1 50); do
		pgrep -f "Agent Command.app/Contents/MacOS/Agent Command" >/dev/null 2>&1 || break
		sleep 0.2
	done
	open "$app"
	say "opened $app"
}

# put puts file src in place of bin_dir's file name. Removed first: macOS
# kills a binary overwritten in place.
put() {
	rm -f "$bin_dir/$2"
	cp "$1" "$bin_dir/$2"
	chmod 0755 "$bin_dir/$2"
}

# put_back puts Homebrew's copies back, and forgets them.
put_back() {
	for n in "${names[@]}"; do
		if [ -f "$keep/$n" ]; then put "$keep/$n" "$n"; fi
	done
	rm -rf "$keep"
}

on() {
	local build=1
	for a in "$@"; do
		case "$a" in
		--no-build) build=0 ;;
		*) die "unknown flag $a" ;;
		esac
	done
	local version
	version="$(brew_version)"
	if [ ! -f "$keep/target" ]; then
		mkdir -p "$keep"
		for n in "${names[@]}"; do cp "$bin_dir/$n" "$keep/$n"; done
		echo "$version" >"$keep/version"
		echo "$bin_dir" >"$keep/target"
		say "kept Homebrew's acmd $version"
	fi
	if [ "$build" = 1 ]; then
		say "building $version from $root"
		ACMD_VERSION="$version" "$root/scripts/build-app.sh"
	fi
	[ -f "$dist/agent-command" ] || die "no build at $dist/agent-command (run without --no-build)"
	[ -d "$dist/Agent Command.app" ] || die "no app at $dist/Agent Command.app (run without --no-build)"
	for n in "${names[@]}"; do put "$dist/agent-command" "$n"; done
	local want got
	want="$("$dist/agent-command" version)"
	got="$("$link" version)"
	if [ "$got" != "$want" ]; then
		put_back
		die "$link still runs $got, not the build: put Homebrew's acmd back"
	fi
	say "acmd is now $got"
	restart
	reopen "$dist/Agent Command.app"
}

off() {
	if [ -f "$keep/target" ]; then
		put_back
		say "put Homebrew's acmd back"
	elif [ "$upgraded" = 0 ]; then
		say "no copy kept: reinstalling acmd"
		brew reinstall acmd
	fi
	say "acmd is now $("$link" version)"
	restart
	reopen "$installed_app"
}

status() {
	if [ -f "$keep/target" ]; then
		say "on: $("$link" version) (Homebrew's $(brew_version) is kept)"
	else
		say "off: $("$link" version)"
	fi
}

case "${1:-}" in
on) shift; on "$@" ;;
off) off ;;
status) status ;;
*) die "usage: try-local.sh on [--no-build] | off | status" ;;
esac
