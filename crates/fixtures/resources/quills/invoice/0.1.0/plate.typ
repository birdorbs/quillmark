#import "@local/quillmark-helper:0.2.0" as qm

#let d = qm.data

#let ink-color = rgb("#1c2522")
#let accent = rgb("#2c5845")
#let paper = rgb("#f3efe6")
#let muted = rgb("#69716d")
#let hairline = rgb("#dad3c6")
#let serif = "Instrument Serif"
#let sans = "Figtree"

#let long-date = "[month repr:long] [day padding:none], [year]"
#let symbols = (USD: "$", EUR: "€", GBP: "£")
#let term-days = (due_on_receipt: 0, net_15: 15, net_30: 30, net_60: 60)
#let term-labels = (due_on_receipt: "Due on receipt", net_15: "Net 15", net_30: "Net 30", net_60: "Net 60")

#let money(x) = {
  let cents = int(calc.round(calc.abs(x) * 100))
  let whole = str(calc.quo(cents, 100))
  let frac = calc.rem(cents, 100)
  let groups = ()
  while whole.len() > 3 {
    groups.insert(0, whole.slice(whole.len() - 3))
    whole = whole.slice(0, whole.len() - 3)
  }
  groups.insert(0, whole)
  let sign = if x < 0 { "−" } else { "" }
  sign + symbols.at(d.currency, default: "") + groups.join(",") + "." + (if frac < 10 { "0" }) + str(frac)
}

#let quantity(x) = if calc.fract(x) == 0 { str(int(x)) } else { str(x) }

#let lines = d.items.map(row => row.quantity * row.rate)
#let subtotal = lines.sum(default: 0)
#let tax = calc.round(subtotal * d.tax_rate / 100, digits: 2)
#let total = subtotal + tax
#let paid = d.status.value == "paid"
#let balance = if paid { 0 } else { total }
#let due = if d.issued != none and d.terms != "" {
  d.issued + duration(days: term-days.at(d.terms))
}

#let initials = (
  qm
    .str(d.from.name)
    .split(" ")
    .filter(w => w.len() > 0 and w.first().match(regex("\p{L}")) != none)
    .map(w => upper(w.first()))
)
#let billed = d.bill_to.name != "" or d.bill_to.attention != "" or d.bill_to.address != ""
#let monogram = initials.slice(0, calc.min(2, initials.len())).join(default: "")

#set document(
  title: "Invoice " + qm.str(d.number),
  author: qm.str(d.from.name),
)
#set page(
  paper: "us-letter",
  margin: (x: 0.8in, top: 0.62in, bottom: 0.95in),
  background: context {
    let end = query(<band-end>).first(default: none)
    if end != none and end.location().page() == here().page() {
      place(top, rect(width: 100%, height: end.location().position().y + 16pt, fill: paper))
    }
  },
  footer: {
    set text(size: 7.5pt, fill: muted)
    line(length: 100%, stroke: 0.5pt + hairline)
    v(-2pt)
    grid(
      columns: (1fr, 1fr),
      align: (left, right),
      qm.ink(d, "from.name"),
      if d.number != "" [Invoice #qm.ink(d, "number")],
    )
  },
)
#set text(font: sans, size: 9.5pt, fill: ink-color, number-type: "lining", number-width: "tabular")
#set par(leading: 0.6em, spacing: 0.9em)
#set strong(delta: 200)

#let label(body) = text(size: 7pt, weight: "semibold", tracking: 0.12em, fill: muted, upper(body))

#let mark = box(
  width: 30pt,
  height: 30pt,
  radius: 15pt,
  fill: accent,
  align(center + horizon, text(font: serif, size: 15pt, fill: paper, baseline: -0.5pt, monogram)),
)

#grid(
  columns: (1fr, 2.4in),
  align: (left + top, right + top),
  grid(
    columns: (auto, 1fr),
    column-gutter: 11pt,
    align: horizon,
    if monogram != "" { mark },
    text(font: serif, size: 21pt, qm.ink(d, "from.name")),
  ),
  {
    block(below: 9pt, text(font: serif, style: "italic", size: 44pt, fill: accent, top-edge: "cap-height", bottom-edge: "baseline")[Invoice])
    block(text(size: 9pt, weight: "medium", tracking: 0.04em, qm.ink(d, "number")))
  },
)

#v(-4pt)
#pad(left: if monogram != "" { 41pt } else { 0pt }, text(size: 8.5pt, fill: muted, qm.ink(d, "from.address")))

#v(22pt)
#grid(
  columns: (1.5fr, 1fr, 1fr, 1.25fr),
  column-gutter: 16pt,
  row-gutter: 6pt,
  if billed { label[Billed to] }, label[Issued], label[Due], label[Amount due],
  [
    #text(weight: "semibold", qm.ink(d, "bill_to.name")) \
    #if d.bill_to.attention != "" [#qm.ink(d, "bill_to.attention") \ ]
    #text(fill: muted, qm.ink(d, "bill_to.address"))
  ],
  qm.ink(d, "issued", long-date),
  [
    #if due != none { due.display(long-date) } \
    #if d.terms != "" { text(fill: muted, qm.region("terms", term-labels.at(d.terms))) }
  ],
  stack(
    spacing: 7pt,
    text(font: serif, size: 26pt, fill: accent, money(balance)),
    ..if paid { (text(size: 8.5pt, fill: muted)[Paid in full],) },
  ),
)
#block(height: 0pt, width: 100%)[] <band-end>

#v(38pt)

#table(
  columns: (1fr, 0.7in, 1in, 1.1in),
  stroke: (x, y) => (bottom: if y == 0 { 0.8pt + ink-color } else { 0.5pt + hairline }),
  inset: (x: 0pt, y: 9pt),
  align: (x, y) => if x == 0 { left } else { right },
  table.header(label[Description], label[Qty], label[Rate], label[Amount]),
  ..d
    .items
    .enumerate()
    .map(((i, row)) => {
      let at = "items." + str(i)
      (
        [
          #text(weight: "medium", qm.ink(row, "description"))
          #if row.detail != "" { linebreak(); text(size: 8.5pt, fill: muted, qm.ink(row, "detail")) }
        ],
        qm.region(at + ".quantity", quantity(row.quantity)),
        qm.region(at + ".rate", money(row.rate)),
        money(lines.at(i)),
      )
    })
    .flatten(),
)

#v(14pt)
#let total-row(name, value, ..args) = (text(fill: muted, ..args, name), text(..args, value))
#block(breakable: false, grid(
  columns: (1fr, 2.75in),
  column-gutter: 0.45in,
  [
    #if d.at("$body", default: "") != "" [
      #label[Notes]
      #v(2pt)
      #set text(size: 9pt)
      #d.at("$body")
    ]
  ],
  {
    grid(
      columns: (1fr, auto),
      align: (left, right),
      row-gutter: 9pt,
      ..total-row[Subtotal][#money(subtotal)],
      ..if d.tax_rate != 0 {
        total-row([Tax (#qm.region("tax_rate", str(d.tax_rate))%)], money(tax))
      },
      grid.cell(colspan: 2, line(length: 100%, stroke: 0.8pt + ink-color)),
      text(font: serif, size: 15pt)[Total],
      text(font: serif, size: 15pt, money(total)),
      ..if paid {
        total-row(
          [Paid #if d.status.paid_on != none { qm.ink(d, "status.paid_on", long-date) }],
          [−#money(total)],
          fill: accent,
        )
      },
      grid.cell(colspan: 2, line(length: 100%, stroke: 0.5pt + hairline)),
      text(weight: "semibold")[Balance due],
      text(weight: "semibold", fill: accent, money(balance)),
    )
    if paid or d.status.value == "draft" {
      let word = if paid { "Paid" } else { "Draft" }
      let tone = if paid { accent } else { muted }
      place(
        bottom + right,
        dx: 0.06in,
        dy: 0.7in,
        rotate(-7deg, qm.region("status", box(
          stroke: 1.6pt + tone,
          radius: 4pt,
          inset: (x: 10pt, y: 6pt),
          align(center, stack(
            spacing: 5pt,
            text(size: 17pt, weight: "bold", tracking: 0.22em, fill: tone, upper(word) + h(-0.22em)),
            ..if paid and d.status.paid_on != none {
              (text(size: 6.5pt, weight: "semibold", tracking: 0.14em, fill: tone, upper(d.status.paid_on.display("[month repr:short] [day padding:none] [year]")) + h(-0.14em)),)
            },
          )),
        ))),
      )
    }
  },
))

#v(1fr)
#block(breakable: false, {
  line(length: 22pt, stroke: 1.6pt + accent)
  v(4pt)
  grid(
    columns: (1.4fr, 1fr, 1fr),
    column-gutter: 16pt,
    row-gutter: 6pt,
    if d.pay_to != "" { label[Payment details] },
    label[Terms],
    if d.from.email != "" { label[Questions] },
    text(size: 9pt, qm.ink(d, "pay_to")),
    text(size: 9pt)[
      #if d.terms != "" { qm.region("terms", term-labels.at(d.terms)) }
      #if due != none and not paid [ \ Payable by #due.display(long-date)]
      #if paid [ \ Settled in full]
    ],
    text(size: 9pt, qm.ink(d, "from.email")),
  )
})
