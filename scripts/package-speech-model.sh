#!/usr/bin/env bash
# Packages the cross-platform speech model for hosting: Kokoro-82M int8 ONNX,
# its voice embeddings, and the MIT-licensed Misaki English lexicons, laid out
# under onnx/ as the Rust acmd-speech helper expects. Prints the archive's
# SHA-256, which goes in internal/speech/model.go.
#
#   scripts/package-speech-model.sh OUT.tar.gz
#
# Upload it with: gh release create speech-model-v2 OUT.tar.gz --repo brettmostert/homebrew-tap
set -euo pipefail

out="$(cd "$(dirname "$1")" && pwd)/$(basename "$1")"
onnx_base="https://github.com/thewh1teagle/kokoro-onnx/releases/download/model-files-v1.0"
g2p_repo="beshkenadze/kitten-tts-g2p"
g2p_rev="9c692b92682d959d9013a9cfe6a49541997add18"

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT
mkdir -p "$work/onnx"

fetch() { # url dest
	curl -fsSL --retry 3 -o "$2" "$1"
}

fetch "$onnx_base/kokoro-v1.0.int8.onnx" "$work/onnx/kokoro-v1.0.int8.onnx"
fetch "$onnx_base/voices-v1.0.bin" "$work/onnx/voices-v1.0.bin"
fetch "https://huggingface.co/$g2p_repo/resolve/$g2p_rev/us_gold.json" "$work/onnx/us_gold.json"
fetch "https://huggingface.co/$g2p_repo/resolve/$g2p_rev/us_silver.json" "$work/onnx/us_silver.json"

cat > "$work/NOTICE" <<NOTICE
Speech model files for Agent Command, unmodified copies of:

Kokoro-82M by hexgrad, https://huggingface.co/hexgrad/Kokoro-82M
ONNX export (kokoro-v1.0.int8.onnx, voices-v1.0.bin) from
https://github.com/thewh1teagle/kokoro-onnx/releases/tag/model-files-v1.0
License: Apache-2.0 (model weights) / MIT (kokoro-onnx export)

$g2p_repo at revision $g2p_rev (us_gold.json, us_silver.json)
https://huggingface.co/$g2p_repo
Ported from Misaki, https://github.com/hexgrad/misaki
License: MIT
NOTICE

COPYFILE_DISABLE=1 tar -czf "$out" --no-xattrs -C "$work" NOTICE onnx
ls -lh "$out"
shasum -a 256 "$out"
