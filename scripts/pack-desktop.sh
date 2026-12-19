#!/usr/bin/env bash
# Packs the cross-platform Rust desktop UI binary into:
#   <dist>/agent-command-desktop-<version>-<os>-<arch>.tar.gz  (macOS / Linux)
#   <dist>/agent-command-desktop-<version>-windows-<arch>.zip  (Windows)
#
# Usage:
#   scripts/pack-desktop.sh <version> <dist> [binary-path]
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"

if [[ $# -lt 2 || $# -gt 3 ]]; then
	echo "usage: $0 <version> <dist> [binary-path]" >&2
	exit 2
fi

version="$1"
dist="$2"
bin_override="${3:-}"
root="$(cd "$(dirname "$0")/.." && pwd)"

uname_s="$(uname -s)"
case "$uname_s" in
Darwin) os="darwin" ;;
Linux) os="linux" ;;
MINGW* | MSYS* | CYGWIN*) os="windows" ;;
*)
	echo "pack-desktop: unsupported OS: $uname_s" >&2
	exit 1
	;;
esac

case "$(uname -m)" in
x86_64 | amd64) arch="amd64" ;;
aarch64 | arm64) arch="arm64" ;;
*)
	echo "pack-desktop: unknown architecture: $(uname -m)" >&2
	exit 1
	;;
esac

bin_name="agent-command-ui"
if [[ "$os" == "windows" ]]; then
	bin_name="agent-command-ui.exe"
fi

if [[ -n "$bin_override" ]]; then
	src_bin="$bin_override"
else
	(cd "$root/app-desktop" && ACMD_APP_VERSION="${version#v}" cargo build --profile release-thin -p acmd-ui --bin agent-command-ui)
	src_bin="$root/app-desktop/target/release-thin/$bin_name"
fi

if [[ ! -f "$src_bin" ]]; then
	echo "pack-desktop: binary not found: $src_bin" >&2
	exit 1
fi

top="$(mktemp -d)"
trap 'rm -rf "$top"' EXIT
folder="agent-command-desktop-$version"
stage="$top/$folder"
mkdir -p "$stage/bin"
cp "$src_bin" "$stage/bin/$bin_name"
chmod 0755 "$stage/bin/$bin_name" 2>/dev/null || true

mkdir -p "$dist"
dist="$(cd "$dist" && pwd)"
name="agent-command-desktop-$version-$os-$arch"
if [[ "$os" == "windows" ]]; then
	out="$dist/$name.zip"
	if command -v zip >/dev/null 2>&1; then
		(cd "$top" && zip -q -r "$out" "$folder")
	else
		src_win="$(cygpath -w "$top/$folder")"
		out_win="$(cygpath -w "$out")"
		rm -f "$out"
		powershell.exe -NoProfile -NonInteractive -Command \
			"Add-Type -AssemblyName System.IO.Compression.FileSystem; [IO.Compression.ZipFile]::CreateFromDirectory('$src_win', '$out_win', [IO.Compression.CompressionLevel]::Optimal, \$true)"
	fi
	echo "pack-desktop: packed $out"
else
	out="$dist/$name.tar.gz"
	COPYFILE_DISABLE=1 tar -czf "$out" -C "$top" "$folder"
	echo "pack-desktop: packed $out"
fi
