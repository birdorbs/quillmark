#!/usr/bin/env bash
# Renders .docx files through Microsoft Word on macOS, to see a Word export as
# Word lays it out. For each file, Word opens it in the background, saves it as
# PDF, and closes it; pdftoppm turns each page into a PNG.
#
#   scripts/word-render.sh [--window] [--dpi N] [--out DIR] FILE.docx...
#
# Writes DIR/NAME-word.pdf and DIR/NAME-word-PAGE.png (DIR defaults to
# target/word-shots). --window also captures Word's window as
# DIR/NAME-window.png, which needs Screen Recording for the calling app.
#
# Needs Word, `pdftoppm`, and Automation permission for the calling app to
# control Word. Word reads each file through `open`, which its sandbox allows
# anywhere. Writing, it asks once per folder, and a grant does not cover a
# folder made after it, so Word always writes into target/word-shots and the
# script moves the PDF to DIR. On a volume other than the home folder's, grant
# Word target/word-shots once.
set -euo pipefail

stage="$(cd "$(dirname "$0")/.." && pwd)/target/word-shots"
out="$stage"
dpi=100
window=0
files=()
while [ $# -gt 0 ]; do
  case "$1" in
    --window) window=1 ;;
    --dpi) dpi="$2"; shift ;;
    --out) out="$2"; shift ;;
    -h|--help) sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'; exit 0 ;;
    *) files+=("$1") ;;
  esac
  shift
done
[ ${#files[@]} -gt 0 ] || { echo "usage: $0 [--window] [--dpi N] [--out DIR] FILE.docx..." >&2; exit 2; }
mkdir -p "$out" "$stage"
out="$(cd "$out" && pwd)"

word() { osascript - "$@" <<'EOF'
on run argv
  set theOp to item 1 of argv
  set theDoc to item 2 of argv
  tell application "Microsoft Word"
    with timeout of 120 seconds
      if theOp is "exists" then
        return (exists document theDoc) as text
      else if theOp is "close" then
        if exists document theDoc then close document theDoc saving no
      else if theOp is "pdf" then
        save as document theDoc file name (item 3 of argv) file format format PDF
      end if
    end timeout
  end tell
  return ""
end run
EOF
}

window_id() { osascript -l JavaScript - "$1" <<'EOF'
function run(argv) {
  ObjC.import("CoreGraphics");
  const all = ObjC.deepUnwrap(ObjC.castRefToObject(
    $.CGWindowListCopyWindowInfo(0, 0)));
  const ws = all.filter(w => w.kCGWindowOwnerName === "Microsoft Word" && w.kCGWindowLayer === 0);
  const named = ws.find(w => (w.kCGWindowName || "").startsWith(argv[0]));
  return named ? named.kCGWindowNumber : "";
}
EOF
}

failed=0
for f in "${files[@]}"; do
  if [ ! -f "$f" ]; then echo "FAIL $f: no such file"; failed=1; continue; fi
  path="$(cd "$(dirname "$f")" && pwd)/$(basename "$f")"
  doc="$(basename "$path")"
  stem="${doc%.*}"
  rm -f "$out/$stem"-word.pdf "$out/$stem"-word-*.png "$out/$stem"-window.png

  word close "$doc" >/dev/null
  open -g -a "Microsoft Word" "$path"
  opened=0
  for _ in $(seq 1 60); do
    if [ "$(word exists "$doc" 2>/dev/null)" = true ]; then opened=1; break; fi
    sleep 0.5
  done
  if [ "$opened" = 0 ]; then
    echo "FAIL $doc: Word did not open it within 30s (it may be showing a repair or error dialog)"
    failed=1
    continue
  fi

  if [ "$window" = 1 ]; then
    id=""
    for _ in $(seq 1 20); do
      id="$(window_id "$stem")"
      [ -n "$id" ] && break
      sleep 0.5
    done
    sleep 1
    if [ -n "$id" ] && screencapture -x -o -l "$id" "$out/$stem-window.png" 2>/dev/null; then
      echo "     $out/$stem-window.png"
    else
      echo "warn $doc: no window capture; grant Screen Recording to the app running this script"
    fi
  fi

  saved=0
  for _ in 1 2 3 4 5; do
    if word pdf "$doc" "$stage/.$stem-$$.pdf" >/dev/null 2>&1; then saved=1; break; fi
    sleep 1
  done
  for _ in $(seq 1 40); do
    [ "$saved" = 1 ] && pdfinfo "$stage/.$stem-$$.pdf" >/dev/null 2>&1 && break
    sleep 0.5
  done
  word close "$doc" >/dev/null || true
  [ -f "$stage/.$stem-$$.pdf" ] && mv -f "$stage/.$stem-$$.pdf" "$out/$stem-word.pdf"
  if [ "$saved" = 0 ] || ! pdfinfo "$out/$stem-word.pdf" >/dev/null 2>&1; then
    echo "FAIL $doc: Word did not save it as PDF"
    failed=1
    continue
  fi
  pdftoppm -q -r "$dpi" -png "$out/$stem-word.pdf" "$out/$stem-word"
  pages="$(ls "$out/$stem"-word-*.png | wc -l | tr -d ' ')"
  echo "ok   $doc: $pages pages in Word -> $out/$stem-word-*.png"
done
exit "$failed"
