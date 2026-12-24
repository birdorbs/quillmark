#import "@local/quillmark-helper:0.2.0" as qm

// A stored enum value is an id. The words it prints and the color it takes are
// the plate's.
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

// The banner's glyphs are drawn here rather than by the field, so nothing ties
// a click on them to `state` until `qm.region` claims them.
#let banner(level) = {
  let state = states.at(level)
  box(fill: state.ink, inset: (x: 7pt, y: 4pt), outset: (y: 1pt), radius: 2pt, caps(fill: white, state.label))
}

// One label and value for each fact the document answers. A blank one is `none`
// here, and `filter` drops it.
#let facts = (
  // An enum's blank is a value no `values:` list holds: here, nobody has said
  // where the project stands. Guarding on it is what keeps an `else` over the
  // three declared states from rendering one nobody picked.
  if qm.data.state != "" { ([State], qm.region("state")[#banner(qm.data.state)]) },
  // A blank date is `none`. `qm.ink` places the date's ink, so the printed date
  // stays click-to-edit; `qm.data.issued` is the `datetime` itself, for
  // comparison, components, or a package that formats its own.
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

// `$kind` is document-defined: a card may name a kind this quill does not
// declare, so let every other kind fall through. A field declared on the kind
// arrives filled the way a `main` field does, so `card.title` is a plain read
// while `card.at("$body")` — a `$`-sigiled key — still takes its default.
#for card in qm.data.at("$cards", default: ()) {
  if card.at("$kind", default: none) == "milestone" {
    // Every iteration reads through one loop variable, so a print of
    // `card.title` names no card. Its ink is the card's own: compute with
    // `card`, and print and format with `qm.ink(card, ..)`.
    block(width: 100%, above: 2em, stroke: (left: 2pt + accent), inset: (left: 14pt, y: 3pt), {
      if card.title != "" { heading(level: 2, qm.ink(card, "title")) }
      if card.due != none {
        block(below: 1em, caps[Due #qm.ink(card, "due", "[day padding:none] [month repr:long] [year]")])
      }
      card.at("$body", default: "")
    })
  }
}
