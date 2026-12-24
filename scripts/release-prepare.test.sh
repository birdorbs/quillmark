#!/bin/bash
set -euo pipefail

# Covers next-version.sh and last-release-tag.sh, which otherwise run only when
# someone cuts a release.

cd "$(dirname "$0")"
status=0

# check WANT GOT WHAT
check() {
    [ "$2" = "$1" ] && return
    echo "FAIL: $3 → '$2', want '$1'" >&2
    status=1
}

# next WANT CURRENT BUMP RC [OVERRIDE]
next() {
    local want="$1"
    shift
    check "$want" "$(./next-version.sh "$@" 2>/dev/null || echo refused)" "next-version.sh $*"
}

# baseline WANT TAGS [PREFIX]
baseline() {
    check "$1" "$(printf '%s' "$2" | ./last-release-tag.sh "${3:-}" || echo refused)" "last-release-tag.sh [${2//$'\n'/, }]"
}

# An override is the target; the checkbox suffixes it unless it carries an -rc.
next 0.94.0       0.93.1 patch false 0.94.0
next 0.94.0-rc.1  0.93.1 patch true  0.94.0
next 0.94.0-rc.3  0.93.1 patch true  0.94.0-rc.3

# An RC counts on (rc.9 → rc.10) or is promoted to its base, `bump` ignored.
next 0.89.1-rc.10 0.89.1-rc.9 patch true
next 0.89.1       0.89.1-rc.4 minor false

next 0.93.10      0.93.9 patch false
next 0.94.0       0.93.1 minor false
next 0.94.0-rc.1  0.93.1 minor true

# Never an empty string, which the caller would put in the tag.
next refused      0.93.1 major false
next refused      0.93.1-beta.1 patch true

# The newest final release of the line; anything else sorted above it is passed over.
baseline v0.93.1 $'v0.94.0-rc.2\nquillmark-docx-v0.151.0\nv1.2\nv0.93.1\nv0.93.0'
baseline quillmark-docx-v0.151.0 $'v0.152.0\nquillmark-docx-v0.152.0-rc.1\nquillmark-docx-v0.151.0' quillmark-docx-
baseline "" v0.94.0-rc.2

[ "$status" -eq 0 ] && echo "OK: release-prepare versions"
exit "$status"
