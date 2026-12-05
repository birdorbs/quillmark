#import "@local/quillmark-helper:0.2.0" as qm

// The whole point of this fixture: `$body` carries a GFM table, which the
// markdown -> Content -> Typst path lowers to `#table(...)`. Rendering the
// body end-to-end is the coverage: alignment, formatted cells, and ragged
// rows all reach the emitter here, not just the inline codec's unit tests.
#let gold = rgb("#B8902F")
#let night = rgb("#0B1A2A")
#set table(stroke: 0.75pt + gold, fill: (_, y) => if y == 0 { night } else if calc.odd(y) { rgb("#FBF6E9") })
#show table.cell.where(y: 0): set text(fill: gold, weight: "bold")

#block(width: 100%, fill: night, inset: 10pt, text(fill: gold, tracking: 1.5pt, weight: "bold", qm.ink(qm.data, "title")))

#qm.data.at("$body")
