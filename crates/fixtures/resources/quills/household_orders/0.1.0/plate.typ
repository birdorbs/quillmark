#import "@local/quillmark-helper:0.2.0" as qm
#let hints = qm.hints

#let gold = rgb("#B8902F")
#let ink = rgb("#141414")
#let cream = rgb("#FBF6E9")

#let corner(x, y) = place(x + y, dx: if x == left { 30pt } else { -30pt }, dy: if y == top { 30pt } else { -30pt }, rotate(45deg, square(size: 12pt, fill: gold, stroke: 1pt + ink)))

#let frame = {
  place(top + left, dx: 24pt, dy: 24pt, rect(width: 612pt - 48pt, height: 792pt - 48pt, stroke: 2.5pt + gold))
  place(top + left, dx: 30pt, dy: 30pt, rect(width: 612pt - 60pt, height: 792pt - 60pt, stroke: 0.75pt + gold))
  for x in (left, right) { for y in (top, bottom) { corner(x, y) } }
  place(bottom + center, dy: -40pt, line(length: 180pt, stroke: 1pt + gold))
}

#set page(width: 612pt, height: 792pt, margin: 72pt, fill: cream, background: frame)
#set text(font: "Roboto", size: 12pt, fill: ink)
#set par(spacing: 12pt)

#hints.font("Roboto", alt: "Arial")
#hints.chrome(place(top + center, dy: -36pt, text(font: "Cinzel", fill: gold, tracking: 3pt, weight: "bold")[WEST EGG, LONG ISLAND]))

#align(center, image("assets/sunburst.svg", width: 150pt, alt: "A gold Art Deco sunburst"))
#v(-6pt)
#align(center, text(font: "Cinzel", size: 22pt, tracking: 2pt, weight: "bold")[Arrangements])
#v(10pt)

#hints.role("Letter Heading", next: "Letter Body")[
  #hints.tabbed(grid(columns: (72pt, 1fr), [FROM:], [#qm.data.from]))
  #hints.tabbed(grid(columns: (72pt, 1fr), [SUBJECT:], [#qm.data.subject]))
]

#let levels = (
  (format: "decimal", suffix: ".  ", indent: 0pt),
  (format: "lower-letter", suffix: ".  ", indent: 18pt),
)

#hints.list(levels, name: "Letter Paragraph")[
  #hints.role("Letter Body")[
    #hints.label(1)[1.#h(1em)]Five crates of oranges and lemons are to arrive from the fruiterer in New York every Friday, counted at the back door before noon.

    #h(18pt)#hints.label(2)[a.#h(1em)]Every one goes through the machine in the kitchen before the first car turns in.

    #hints.label(1)[2.#h(1em)]The orchestra is to be here by seven o'clock, and it is no thin five-piece affair.
  ]
]

By order,#hints.keep()

#pad(left: 252pt)[#text(font: "Cinzel", weight: "bold", tracking: 1.5pt)[JAY GATSBY]]
