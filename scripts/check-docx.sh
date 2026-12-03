#!/usr/bin/env bash
# Opens each Typst fixture quill's Word export in LibreOffice: every seeded document
# renders to .docx, converts to PDF without error, and comes to no more than
# 1.5 times the pages of Quillmark's own PDF. A ratio, since LibreOffice
# reflows text in the fonts it has.
#
# Needs `soffice` and `pdfinfo` on PATH. QUILLMARK names the CLI binary
# (default: target/debug/quillmark-cli).
set -euo pipefail

cd "$(dirname "$0")/.."
quillmark="${QUILLMARK:-target/debug/quillmark-cli}"
out="$(mktemp -d)"
trap 'rm -rf "$out"' EXIT

pages() { pdfinfo "$1" 2>/dev/null | awk '/^Pages:/ { print $2 }'; }

failed=0
for quill in crates/fixtures/resources/quills/*/*/; do
  name="$(basename "$(dirname "$quill")")"
  grep -q '^ *backend: typst' "$quill/Quill.yaml" || continue
  "$quillmark" render "$quill" --today 2026-01-01 -o "$out/$name.pdf"
  "$quillmark" render "$quill" --today 2026-01-01 -o "$out/$name.docx"
  if ! soffice --headless "-env:UserInstallation=file://$out/profile" \
      --convert-to pdf --outdir "$out/word" "$out/$name.docx" >/dev/null 2>&1 \
      || [ ! -s "$out/word/$name.pdf" ]; then
    echo "FAIL $name: LibreOffice did not convert the Word export"
    failed=1
    continue
  fi
  typst="$(pages "$out/$name.pdf")"
  word="$(pages "$out/word/$name.pdf")"
  if [ $((word * 2)) -gt $((typst * 3)) ]; then
    echo "FAIL $name: $word pages in LibreOffice against $typst"
    failed=1
  else
    echo "ok   $name: $word pages in LibreOffice against $typst"
  fi
done
exit "$failed"
