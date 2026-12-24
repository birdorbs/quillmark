~~~
$quill: office_directory
$kind: main
title: Serifton Branch Directory
author: Pam Bézier
version: 1.0
~~~

Who does what at the **Serifton branch**, as of this morning.

Each person is a `~~~` block with a `$kind:`, and the text under it is theirs.

## People

~~~
$kind: person
name: Mark Downscott
role: Branch Manager
~~~

Use the door. It is *always* open, which is part of the thermostat problem.

~~~
$kind: person
name: Kerning Malone
role: Accounting
~~~

Leaves exactly the right amount of space between things.

~~~
$kind: person
name: Jim Helvetica
role: Sales
~~~

Neutral on most subjects.

## Rooms

~~~
$kind: room
name: Conference room
seats: 10
~~~

Booked by **Mark** until 2027.

~~~
$kind: room
name: Supply closet
seats: 0
~~~

Not a room. See the memo.

## House rules

- **Mugs**: washed by whoever used them
- **Card fields**: match `[A-Za-z_][A-Za-z0-9_]*`
- **Order**: people first, rooms after
