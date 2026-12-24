#import "@local/quillmark-helper:0.2.0" as qm

// An enum stores an id. The plate gives it words and a color.
#let states = (
  on_track: (label: "On track", ink: rgb("#2f6b4f")),
  at_risk: (label: "At risk", ink: rgb("#a3601a")),
  blocked: (label: "Blocked", ink: rgb("#a33a34")),
)
#let accent = rgb("#4b3f8f")
#let muted = rgb("#69657a")
#let hairline = 0.5pt + rgb("#d5d2e0")
#let caps(body, fill: muted) = text(size: 7.5pt, weight: 700, tracking: 0.12em, fill: fill, upper(body))

#set page(paper: "us-letter", margin: (x: 1.1in, y: 1in))
#set text(size: 10.5pt)
#set par(leading: 0.75em, spacing: 1.3em)
#show heading.where(level: 1): set text(size: 25pt, weight: 700)
#show heading.where(level: 1): set block(above: 1.1em, below: 1em)
#show heading.where(level: 2): set text(size: 12pt, weight: 700)
#show heading.where(level: 2): set block(above: 0pt, below: 0.75em)

#caps(fill: accent)[Status report]

// PDF/UA-1 rejects an empty heading, so a blank title prints no heading.
#if qm.data.project != "" [= #qm.ink(qm.data, "project")]

// The plate draws these words, so `qm.region` says which field a click on them opens.
#let banner(level) = {
  let state = states.at(level)
  box(fill: state.ink, inset: (x: 7pt, y: 4pt), outset: (y: 1pt), radius: 2pt, caps(fill: white, state.label))
}

// One label and value per answered field.
#let facts = (
  // A blank enum is `""`, so guard it before looking the id up.
  if qm.data.state != "" { ([State], qm.region("state")[#banner(qm.data.state)]) },
  // A blank date is `none`. `qm.ink` prints it; `qm.data.issued` is the `datetime`
  // itself, to compute with.
  if qm.data.issued != none { ([Issued], qm.ink(qm.data, "issued", "[day padding:none] [month repr:long] [year]")) },
  if qm.data.lead != "" { ([Lead], qm.ink(qm.data, "lead")) },
).filter(fact => fact != none)
#if facts.len() > 0 {
  block(width: 100%, stroke: (y: hairline), inset: (y: 11pt), below: 2em, grid(
    columns: facts.len(),
    column-gutter: 3em,
    row-gutter: 0.8em,
    align: horizon,
    ..facts.map(((label, _)) => caps(label)),
    ..facts.map(((_, value)) => value),
  ))
}

#qm.data.at("$body", default: "")

// A document may hold cards of kinds this quill does not declare. Skip them.
#for card in qm.data.at("$cards", default: ()) {
  if card.at("$kind", default: none) == "milestone" {
    // Compute with `card`, and print with `qm.ink(card, ..)` so a click opens this
    // card's field.
    block(width: 100%, above: 2em, stroke: (left: 2pt + accent), inset: (left: 14pt, y: 3pt), {
      if card.title != "" { heading(level: 2, qm.ink(card, "title")) }
      if card.due != none {
        block(below: 1em, caps[Due #qm.ink(card, "due", "[day padding:none] [month repr:long] [year]")])
      }
      card.at("$body", default: "")
    })
  }
}
