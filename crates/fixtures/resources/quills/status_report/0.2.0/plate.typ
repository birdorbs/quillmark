#import "@local/quillmark-helper:0.2.0" as qm

// An enum stores an id. The plate gives it words and a color.
#let states = (
  on_track: (label: "On track", ink: rgb("#1a1a1a")),
  at_risk: (label: "At risk", ink: rgb("#7a4a00")),
  blocked: (label: "Blocked", ink: rgb("#8f1d1d")),
)
#let ink = rgb("#1a1a1a")
#let strong-rule = 0.5pt + ink
#let light-rule = 0.5pt + rgb("#c9c9c9")
#let label(body) = text(weight: "semibold", body)
#let long-date = "[month repr:long] [day padding:none], [year]"

#set page(paper: "us-letter", margin: 1in)
#set text(font: "Public Sans", size: 10pt, fill: ink)
#set par(leading: 0.65em, spacing: 1em)
#show strong: set text(weight: "semibold")
#show heading: set text(weight: "semibold")
#show heading.where(level: 1): set text(size: 20pt)
#show heading.where(level: 2): set text(size: 12pt)
#show heading.where(level: 2): set block(above: 1.8em, below: 0.8em)
#set table(
  inset: (x, _) => (left: if x == 0 { 0pt } else { 12pt }, right: 0pt, y: 5pt),
  stroke: (_, y) => (top: if y < 2 { strong-rule } else { light-rule }, bottom: light-rule),
)

// PDF/UA-1 wants a first heading of level 1 and rejects an empty one, so a blank project
// leaves the heading to the report's own name.
#if qm.data.project == "" [= Status report] else {
  heading(level: 1, qm.ink(qm.data, "project"))
  text(size: 12pt)[Status report]
}

// One label and value per answered field.
#let facts = (
  // A blank enum is `""`, so guard it before looking the id up. The plate writes the
  // words, so `qm.region` says which field a click on them opens.
  if qm.data.state != "" {
    let state = states.at(qm.data.state)
    ([Status], qm.region("state", text(fill: state.ink, label(state.label))))
  },
  // A blank date is `none`. `qm.ink` prints it; `qm.data.issued` is the `datetime`
  // itself, to compute with.
  if qm.data.issued != none { ([Report date], qm.ink(qm.data, "issued", long-date)) },
  if qm.data.lead != "" { ([Prepared by], qm.ink(qm.data, "lead")) },
).filter(fact => fact != none)
#if facts.len() > 0 {
  block(above: 1.6em, below: 1.6em, grid(
    columns: (auto, 1fr),
    inset: (x, _) => (left: if x == 0 { 0pt } else { 18pt }, y: 5pt),
    stroke: (_, y) => (
      top: if y == 0 { strong-rule } else { light-rule },
      bottom: if y == facts.len() - 1 { strong-rule },
    ),
    ..facts.map(((name, value)) => (label(name), value)).flatten(),
  ))
}

#qm.data.at("$body", default: "")

// A document may hold cards of kinds this quill does not declare. Skip them.
#let milestones = qm.data.at("$cards", default: ()).filter(card => card.at("$kind", default: none) == "milestone")
#if milestones.len() > 0 {
  v(0.6em)
  table(
    columns: (1fr, auto),
    table.header(label[Milestone], label[Due]),
    // Compute with `card`, and print with `qm.ink(card, ..)` so a click opens this
    // card's field.
    ..milestones.map(card => (
      {
        if card.title != "" { block(below: 0.6em, label(qm.ink(card, "title"))) }
        card.at("$body", default: "")
      },
      if card.due != none { qm.ink(card, "due", "[month repr:short] [day padding:none], [year]") },
    )).flatten(),
  )
}
