#import "@local/quillmark-helper:0.2.0" as qm

#set page(width: 612pt, height: 792pt, margin: 72pt)

#let departments = (
  reception: "Reception",
  sales: "Sales",
  accounting: "Accounting",
  warehouse: "Warehouse",
)

#if qm.data.full_name != "" [= #qm.ink(qm.data, "full_name")]
#if qm.data.department != "" {
  qm.region("department")[#departments.at(qm.data.department)]
}

#emph(qm.ink(qm.data, "headline"))

#qm.ink(qm.data, "bio")

// `roster` gives every member in schema order, held or not, then each item the
// document adds. Claiming the row's path makes an unticked box clickable. Only
// an added item has a `title` of its own to print.
#for row in qm.roster(qm.data, "qualifications") {
  let title = if row.held and "title" in row.value { qm.ink(row.value, "title") } else { row.title }
  qm.region(row.path)[#(if row.held { "[x]" } else { "[ ]" }) #title]
  if row.held and row.value.detail != "" [ (#qm.ink(row.value, "detail"))]
  linebreak()
}

#for line in qm.ink(qm.data, "references") [Reference: #line \ ]

#for posting in qm.data.postings [#qm.ink(posting, "place"), #qm.ink(posting, "years") years \ ]
