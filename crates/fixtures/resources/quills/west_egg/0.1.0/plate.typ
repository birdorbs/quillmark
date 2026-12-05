#import "@local/quillmark-helper:0.2.0" as qm

#let gold = rgb("#B8902F")
#let night = rgb("#0B1A2A")

#set page(margin: (top: 96pt, rest: 64pt), header: place(top + left, dx: -64pt, dy: 24pt, block(width: 100% + 128pt, height: 36pt, fill: night, align(center + horizon, text(font: "Cinzel", fill: gold, tracking: 4pt, weight: "bold")[WEST EGG]))))
#set text(font: "Figtree")

// Advanced: Use show filter to color text
#show regex("(?i)green light"): it => text(fill: rgb("#2e7d32"))[#it]

// Filters like `String` render to code mode automatically,
#text(font: "Cinzel", size: 20pt, weight: "bold")[#qm.ink(qm.data, "title")]
#v(-8pt)
#line(length: 100%, stroke: 1.5pt + gold)

// When using filters in markup mode,
// add `#` before the template expression to enter code mode.
*Author: #qm.ink(qm.data, "author")*

*Drink of the Evening: #qm.ink(qm.data, "drink")*


#qm.data.at("$body")

// Present each sub-document programatically
#for card in qm.data.at("$cards") {
  if card.at("$kind", default: none) == "overheard" [
    #block(inset: (left: 12pt), stroke: (left: 3pt + gold))[*#qm.ink(card, "author")*: _#card.at("$body") _]
  ]
}


#if qm.data.picture != "" {
  image(qm.str(qm.data.picture), width: 100%, alt: qm.str(qm.data.picture_alt))
}
