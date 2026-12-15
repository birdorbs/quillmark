#!/bin/bash
# Builds this package into pkg/, the module the Typst to Word page loads, with its WASM
# brotli-compressed beside it as docx_bg.wasm.br, which converter/wasm.ts fetches. `--ci`
# takes the fast-compiling profile, as scripts/build-wasm.sh does, and a fast brotli level.
set -euo pipefail

PROFILE="wasm-release"
QUALITY=11
for arg in "$@"; do
    case "$arg" in
        --ci) PROFILE="wasm-ci"; QUALITY=5 ;;
        *) echo "Usage: $0 [--ci]" >&2; exit 2 ;;
    esac
done

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$HERE/../.."

LOCKED_WBG=$(grep -A1 '^name = "wasm-bindgen"$' "$ROOT/Cargo.lock" | sed -n 's/^version = "\(.*\)"/\1/p')
if ! command -v wasm-bindgen &> /dev/null || [ "$(wasm-bindgen --version | awk '{print $2}')" != "$LOCKED_WBG" ]; then
    echo "Needs wasm-bindgen-cli $LOCKED_WBG: cargo install wasm-bindgen-cli --version $LOCKED_WBG" >&2
    exit 1
fi

cargo build --manifest-path "$ROOT/Cargo.toml" --locked -p quillmark-site-converter \
    --target wasm32-unknown-unknown --profile "$PROFILE"

rm -rf "$HERE/pkg"
wasm-bindgen --target web --omit-default-module-path --out-dir "$HERE/pkg" --out-name docx \
    "$ROOT/target/wasm32-unknown-unknown/$PROFILE/quillmark_site_converter.wasm"

node -e '
const { readFileSync, writeFileSync } = require("node:fs");
const { brotliCompressSync, constants } = require("node:zlib");
const [path, quality] = process.argv.slice(1);
const data = readFileSync(path);
writeFileSync(path + ".br", brotliCompressSync(data, { params: {
    [constants.BROTLI_PARAM_QUALITY]: Number(quality),
    [constants.BROTLI_PARAM_LGWIN]: 24,
    [constants.BROTLI_PARAM_SIZE_HINT]: data.length,
} }));
' "$HERE/pkg/docx_bg.wasm" "$QUALITY"
