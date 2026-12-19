#!/usr/bin/env bash
# Packs acmd for Scoop as <dist>/acmd-<version>-windows-<arch>.zip, for amd64
# and arm64. Each holds acmd.exe and acmdw.exe, the logon task's launcher, at
# its top. Cross-compiled with cgo off, on any OS. It checks each binary names
# the version and is built for its architecture, that acmdw opens no
# console window, and that acmd.exe has its web UI.
#   pack-windows.sh <version> <dist>
set -euo pipefail

[[ $# -eq 2 ]] || { sed -n '7p' "$0" >&2; exit 2; }
version=$1 dist=$2
root="$(cd "$(dirname "$0")/.." && pwd)"
mkdir -p "$dist"
dist="$(cd "$dist" && pwd)"
top="$(mktemp -d)"
trap 'rm -rf "$top"' EXIT

for arch in amd64 arm64; do
	case "$arch" in
	amd64)
		zig_target="x86_64-windows-gnu"
		machine="x86-64"
		;;
	arm64)
		zig_target="aarch64-windows-gnu"
		machine="(Aarch64|ARM64)" # macOS's file says Aarch64, Linux's ARM64
		;;
	esac
	"$root/scripts/build-ghostty.sh" --vt-only "$zig_target"
	make -C "$root" build-windows WINDOWS_ARCH="$arch" WINDOWS_CGO=1 VERSION="$version" DIST="$top"
	out="$top/windows-$arch"
	for exe in acmd.exe acmdw.exe; do
		info="$(go version -m "$out/$exe")"
		grep -q "GOOS=windows" <<<"$info" && grep -q "GOARCH=$arch" <<<"$info" || {
			echo "pack-windows: $exe isn't built for windows/$arch:" >&2
			echo "$info" >&2
			exit 1
		}
	done
	go version -m "$out/acmd.exe" | grep -q "libghostty" || {
		echo "pack-windows: acmd.exe was built without libghostty" >&2
		exit 1
	}
	# -trimpath keeps -ldflags out of the build info, and a Windows binary
	# can't run here: the version is in it as a string.
	LC_ALL=C grep -aqF "$version" "$out/acmd.exe" || {
		echo "pack-windows: acmd.exe doesn't name version $version" >&2
		exit 1
	}
	"$root/scripts/check-web.sh" "$out/acmd.exe"
	# acmd.exe is a console program; acmdw.exe a GUI one, so no window opens.
	file "$out/acmd.exe" | grep -Eq "\(console\).*$machine" || { echo "pack-windows: acmd.exe: $(file "$out/acmd.exe")" >&2; exit 1; }
	file "$out/acmdw.exe" | grep -Eq "\(GUI\).*$machine" || { echo "pack-windows: acmdw.exe: $(file "$out/acmdw.exe")" >&2; exit 1; }
	files=(acmd.exe acmdw.exe)
	speech_bin=""
	case "$arch" in
	amd64) speech_bin="${ACMD_SPEECH_WIN_AMD64:-}" ;;
	arm64) speech_bin="${ACMD_SPEECH_WIN_ARM64:-}" ;;
	esac
	if [[ -n "$speech_bin" ]]; then
		cp "$speech_bin" "$out/acmd-speech.exe"
		files+=(acmd-speech.exe)
	fi
	name="acmd-$version-windows-$arch.zip"
	rm -f "$dist/$name"
	(cd "$out" && zip -q -X "$dist/$name" "${files[@]}")
	echo "pack-windows: packed $dist/$name"
done
