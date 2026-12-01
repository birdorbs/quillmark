#import "@local/quillmark-helper:0.2.0" as qm

#set page(width: 6in, height: 5in, margin: 0.6in)
#set text(size: 9.5pt)

#let money(amount) = {
  let cents = int(calc.round(amount * 100))
  let digits = str(calc.quo(cents, 100)).rev().clusters()
  let whole = ""
  for (i, digit) in digits.enumerate() {
    if i > 0 and calc.rem(i, 3) == 0 { whole = "," + whole }
    whole = digit + whole
  }
  let rest = calc.rem(cents, 100)
  "$" + whole + "." + (if rest < 10 { "0" } else { "" }) + str(rest)
}

#let lines = qm.data.at("$cards", default: ()).filter(card => card.at("$kind", default: none) == "line")
#let subtotal = lines.map(card => card.quantity * card.rate).sum(default: 0)
#let tax = subtotal * qm.data.tax_rate / 100

#grid(
  columns: (1fr, auto),
  text(size: 20pt, weight: "bold", qm.ink(qm.data, "seller")),
  align(right, text(fill: luma(110))[
    Invoice #qm.ink(qm.data, "number") \
    #if qm.data.issued != none { qm.ink(qm.data, "issued", "[day padding:none] [month repr:long] [year]") }
  ]),
)

#v(18pt)
#text(size: 8pt, fill: luma(110))[BILL TO] \
#qm.ink(qm.data, "bill_to")
#v(14pt)

#table(
  columns: (1fr, auto, auto, auto),
  align: (left, right, right, right),
  stroke: (x: none, y: 0.5pt + luma(200)),
  inset: (x: 0pt, y: 7pt),
  column-gutter: 16pt,
  table.header(
    ..("Item", "Qty", "Rate", "Amount").map(label => text(size: 8pt, fill: luma(110), upper(label))),
  ),
  ..lines.map(card => (
    qm.ink(card, "item"),
    qm.ink(card, "quantity"),
    qm.region(card.at("$path") + "rate", money(card.rate)),
    money(card.quantity * card.rate),
  )).flatten(),
)

#align(right, grid(
  columns: (auto, 1.1in),
  align: (left, right),
  row-gutter: 7pt,
  column-gutter: 16pt,
  text(fill: luma(110))[Subtotal], money(subtotal),
  text(fill: luma(110))[Tax (#qm.ink(qm.data, "tax_rate")%)], money(tax),
  text(weight: "bold")[Total], text(weight: "bold", money(subtotal + tax)),
))

#v(12pt)
#qm.data.at("$body", default: "")
