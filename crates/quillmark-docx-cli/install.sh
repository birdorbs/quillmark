#!/bin/sh
# Installs qmdocx from a quillmark-docx GitHub Release, on Linux or macOS:
#
#   curl -fsSL https://raw.githubusercontent.com/birdorbs/quillmark/main/crates/quillmark-docx-cli/install.sh | sh
#
# QMDOCX_VERSION names a release, as 1.0.0 (default: the newest).
# QMDOCX_INSTALL_DIR is where qmdocx goes (default: ~/.local/bin).

set -eu

repo=birdorbs/quillmark

fail() {
    echo "qmdocx install: $*" >&2
    exit 1
}

for tool in curl tar uname mktemp; do
    command -v "$tool" >/dev/null 2>&1 || fail "$tool is required"
done
if command -v sha256sum >/dev/null 2>&1; then
    sha256() { sha256sum "$1" | cut -d' ' -f1; }
elif command -v shasum >/dev/null 2>&1; then
    sha256() { shasum -a 256 "$1" | cut -d' ' -f1; }
else
    fail "sha256sum or shasum is required"
fi

case "$(uname -s)" in
    Linux) os=unknown-linux-musl ;;
    Darwin) os=apple-darwin ;;
    *) fail "no prebuilt qmdocx for $(uname -s); on Windows, use install.ps1" ;;
esac
case "$(uname -m)" in
    x86_64 | amd64) arch=x86_64 ;;
    arm64 | aarch64) arch=aarch64 ;;
    *) fail "no prebuilt qmdocx for $(uname -m); with Rust, run: cargo install quillmark-docx-cli --locked" ;;
esac
target="$arch-$os"
[ "$target" != x86_64-apple-darwin ] ||
    fail "no prebuilt qmdocx for Intel Macs; with Rust, run: cargo install quillmark-docx-cli --locked"

version="${QMDOCX_VERSION:-}"
if [ -z "$version" ]; then
    version=$(curl -fsSL "https://api.github.com/repos/$repo/releases?per_page=100" |
        grep -o '"tag_name": *"quillmark-docx-v[0-9]*\.[0-9]*\.[0-9]*"' |
        head -n 1 | sed 's/.*quillmark-docx-v//; s/"$//') ||
        fail "could not read the releases of $repo"
    [ -n "$version" ] || fail "found no quillmark-docx release"
fi

dir="${QMDOCX_INSTALL_DIR:-$HOME/.local/bin}"
name="quillmark-docx-cli-$target-v$version"
url="https://github.com/$repo/releases/download/quillmark-docx-v$version/$name.tar.gz"

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

echo "Downloading qmdocx $version for $target"
curl -fsSL -o "$tmp/$name.tar.gz" "$url" ||
    fail "the $version release has no $target archive; with Rust, run: cargo install quillmark-docx-cli --locked"
curl -fsSL -o "$tmp/$name.tar.gz.sha256" "$url.sha256" ||
    fail "the $version release has no checksum for $name.tar.gz"
[ "$(sha256 "$tmp/$name.tar.gz")" = "$(cut -d' ' -f1 "$tmp/$name.tar.gz.sha256")" ] ||
    fail "$name.tar.gz does not match its checksum"

tar -xzf "$tmp/$name.tar.gz" -C "$tmp"
mkdir -p "$dir"
cp "$tmp/$name/qmdocx" "$dir/qmdocx"
chmod 755 "$dir/qmdocx"

echo "Installed $("$dir/qmdocx" --version) to $dir/qmdocx"
case ":$PATH:" in
    *":$dir:"*) ;;
    *) echo "Add $dir to your PATH to run qmdocx from anywhere." ;;
esac
