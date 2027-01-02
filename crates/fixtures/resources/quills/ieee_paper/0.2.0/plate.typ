#import "@local/quillmark-helper:0.2.0" as qm
#import "@preview/charged-ieee:0.1.4": ieee
#let d = qm.data

#show: ieee.with(
  title: [#qm.ink(d, "$title")],
  abstract: if d.at("$body") != "" { d.at("$body") },
  authors: d.authors.map(a => {
    let o = (name: qm.str(a.name))
    for k in ("department", "organization", "location") { if a.at(k) != "" { o.insert(k, qm.ink(a, k)) } }
    if a.email != "" { o.insert("email", qm.str(a.email)) }
    o
  }),
  index-terms: d.index_terms,
  paper-size: if d.layout.paper_size == "a4" { "a4" } else { "us-letter" },
  bibliography: if d.at("$bibliography") != none { bibliography(d.at("$bibliography")) },
  figure-supplement: if d.layout.figure_supplement == "Figure" [Figure] else [Fig.],
)
#set table(inset: (x: 8pt, y: 4pt), stroke: (x, y) => if y <= 1 { (top: 0.5pt) },
  fill: (x, y) => if y > 0 and calc.rem(y, 2) == 0 { rgb("#efefef") })

// A quote's body arrives as paragraphs, which the template would indent.
#show quote.where(block: true): set par(first-line-indent: 0pt)

// The template leaves the number off these, so a reference to one prints its title.
#let unnumbered = ([Acknowledgment], [Acknowledgement], [Acknowledgments], [Acknowledgements])

#for card in d.at("$cards", default: ()) {
  // PDF/UA-1 rejects an empty heading, so a section with a blank title prints its text alone.
  if card.at("$title", default: "") != "" {
    let title = qm.ink(card, "$title")
    if title in unnumbered { heading(numbering: none, title) } else { heading(title) }
  }
  parbreak()
  card.at("$body", default: none)
}
