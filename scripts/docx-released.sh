#!/bin/bash
set -e
set -o pipefail

# Exits 0 when the quillmark-docx at HEAD is the one a release already
# published: its version carries a tag, nothing under the crate changed since
# that tag, and crates.io holds that version, which a tag pushed by a release
# whose publish then failed does not. A Quillmark release runs it before
# bumping and before tagging.
# Quillmark's crates publish with the workspace's docx requirement, which
# crates.io resolves to the newest docx release, so a docx change that has not
# been released would reach no one who installs the Quillmark release claiming
# it. The tag is `quillmark-docx-v<version>`, or `v<version>` for the releases
# cut in lockstep with Quillmark.

cd "$(dirname "$0")/.."

VERSION=$(cargo metadata --format-version=1 --no-deps --locked \
    | jq -r '.packages[] | select(.name == "quillmark-docx") | .version')

TAG=""
for candidate in "quillmark-docx-v${VERSION}" "v${VERSION}"; do
    if git rev-parse -q --verify "refs/tags/${candidate}" >/dev/null; then
        TAG="$candidate"
        break
    fi
done

if [ -z "$TAG" ]; then
    echo "::error::quillmark-docx ${VERSION} has no release tag. Release it first: Prepare Release with crate quillmark-docx." >&2
    exit 1
fi

if ! git diff --quiet "$TAG" HEAD -- crates/quillmark-docx; then
    echo "::error::crates/quillmark-docx changed since ${TAG}. Release it first: Prepare Release with crate quillmark-docx." >&2
    git diff --stat "$TAG" HEAD -- crates/quillmark-docx >&2
    exit 1
fi

STATUS=$(curl -s -o /dev/null -w '%{http_code}' \
    -A "quillmark-release (https://github.com/birdorbs/quillmark)" \
    "https://crates.io/api/v1/crates/quillmark-docx/${VERSION}" || true)
if [ "$STATUS" != "200" ]; then
    echo "::error::crates.io does not hold quillmark-docx ${VERSION} (HTTP ${STATUS:-none}), though ${TAG} exists: re-run the failed publish of ${TAG} in the Release workflow." >&2
    exit 1
fi

echo "quillmark-docx ${VERSION} is released as ${TAG}."
