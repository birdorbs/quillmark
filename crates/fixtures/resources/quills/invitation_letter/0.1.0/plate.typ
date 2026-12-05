#import "@local/quillmark-helper:0.2.0" as qm
#let hints = qm.hints

#set page(width: 612pt, height: 792pt, margin: 72pt)
#set text(size: 12pt)
#set par(spacing: 12pt)

#hints.font("Roboto", alt: "Arial")
#hints.chrome(place(top + center, dy: -36pt)[*WEST EGG, LONG ISLAND*])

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
    #hints.label(1)[1.#h(1em)]The honor would be entirely mine if you would attend my little party tonight. I have seen you several times, and had intended to call on you long before.

    #h(18pt)#hints.label(2)[a.#h(1em)]The orchestra arrives by seven o'clock, and it is no thin five-piece affair.

    #hints.label(1)[2.#h(1em)]My chauffeur will call for your reply.
  ]
]

Respectfully,#hints.keep()

#pad(left: 252pt)[JAY GATSBY]
