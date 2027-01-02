~~~
$quill: status_report
project: Harbor Migration
issued: 2026-01-15
state: at_risk
lead: Jane Doe
~~~

The cutover rehearsal slipped a week while the data owners review the **field mapping**. Production cutover holds its date if they *sign off* by the rehearsal.

~~~
$kind: milestone
title: Cutover rehearsal
due: 2026-02-02
~~~

Sign-off pending from the data owners.

- Field mapping, 14 of 20 tables
- Rollback script

~~~
$kind: milestone
title: Production cutover
due: 2026-02-16
~~~

Holds its date if the rehearsal passes.
