#import "@local/quillmark-helper:0.2.0" as qm
#import "@local/tonguetoquill-usaf-memo:3.0.0": backmatter, date-pattern, frontmatter, indorsement, mainmatter

// The package computes with these as strings (`upper`, joins, emptiness), so
// each `text` field reaches it through `qm.str`.
#let strs(values) = values.map(qm.str)

// `frontmatter` and the date's pattern must agree on the style, so its blank is
// resolved once, to the package's default.
#let memo_style = if qm.data.memo_style != "" { qm.data.memo_style } else { "usaf" }

// A blank date is dated by hand at signing, so a text widget takes its place, set
// like the printed date: body face and size, flush right. The width scales with
// `font_size`, and 10em clears the longest date, "September 28, 2026" at 8.03em.
#let dating-field(name, field) = {
  let date_size = qm.data.font_size * 1pt
  qm.form-field(
    name,
    type: "text",
    width: 10 * date_size,
    height: date_size,
    field: field,
    font: "times",
    size: date_size,
    align: "right",
  )
}

#show: frontmatter.with(
  letterhead_title: qm.str(qm.data.letterhead_title),
  letterhead_caption: strs(qm.data.letterhead_caption),
  letterhead_seal_subtitle: qm.str(qm.data.letterhead_seal_subtitle),
  // The blank omits the seal.
  ..if qm.data.letterhead_seal != "" {
    (letterhead_seal: if qm.data.letterhead_seal == "birdorbs" {
      image("assets/birdorbs_seal.svg", alt: "Seal of Birdorbs Paper Company")
    } else if qm.data.letterhead_seal == "dod" {
      image("assets/dod_seal.png", alt: "Seal of the Department of Defense")
    } else {
      image("assets/dow_seal.png", alt: "Seal of the Department of War")
    })
  },

  // `qm.ink` keeps the date click-to-edit through the package's own formatting. It
  // is `none` for a blank date, which seats `dating_field` instead.
  date: qm.ink(qm.data, "date", date-pattern(memo-style: memo_style)),
  dating_field: dating-field("Date", "date"),

  memo_for: strs(qm.data.memo_for),

  // No sender makes it a Memorandum for Record.
  ..if qm.data.memo_from.len() > 0 { (memo_from: strs(qm.data.memo_from)) },

  subject: qm.data.subject,

  references: qm.data.references,
  footer_tag_line: qm.data.tag_line,
  classification_level: qm.data.classification.value,
  dissemination: qm.str(qm.data.dissemination),

  // These fields exist only where `classification` reads CUI.
  ..if qm.data.classification.value == "CUI" {
    (
      cui_controlled_by: qm.str(qm.data.classification.controlled_by),
      cui_category: qm.str(qm.data.classification.category),
      cui_limited_dissemination: qm.str(qm.data.classification.limited_dissemination),
      cui_poc: qm.str(qm.data.classification.poc),
    )
  },

  memo_style: memo_style,

  font_size: qm.data.font_size * 1pt,

  memo_for_cols: 1,
)

#mainmatter[
  #qm.data.at("$body")
]

#backmatter(
  signature_block: strs(qm.data.signature_block),
  signing_field: qm.signature-field("Signature", field: "signature_block"),

  cc: strs(qm.data.cc),
  distribution: strs(qm.data.distribution),
  attachments: strs(qm.data.attachments),
)

#for (i, card) in qm.data.at("$cards").enumerate() {
  if card.at("$kind", default: none) == "indorsement" {
    // An unset body is `""`; `[]` lets the package collapse the space around it.
    let body = card.at("$body", default: "")
    let body_content = if type(body) == str { [] } else { body }
    // `$path` addresses this card's own fields. `i` counts cards of every kind, so it
    // only makes widget names unique.
    let resolved_date = qm.ink(card, "date", date-pattern(memo-style: memo_style))
    let dating_field = dating-field("Ind_" + str(i) + "_Date", card.at("$path") + "date")
    indorsement(
      from: qm.str(card.from),
      // `for` is a Typst keyword, so `card.for` does not parse.
      to: qm.str(card.at("for")),
      signature_block: strs(card.signature_block),
      signing_field: qm.signature-field(
        "Ind_" + str(i) + "_Signature",
        field: card.at("$path") + "signature_block",
      ),
      // A blank format takes the package's default.
      ..if card.format != "" { (format: card.format) },
      date: resolved_date,
      dating_field: dating_field,
      action: card.action,
      body_content,
    )
  }
}
