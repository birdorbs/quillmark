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
