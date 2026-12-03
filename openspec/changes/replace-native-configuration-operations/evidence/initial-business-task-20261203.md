# Initial business-process and task publication (2026-12-03)

This component implements the measured coupled BusinessProcess/Task
first-publication graph. It does not invoke the installed platform.
Each process has a BPr and BPrPoints relation; a Task has one main
relation with zero, singleton, or composite inverse process/point
references. Native route point records use the staged flowchart's
typed point UUIDs in reference byte order and their declared TabOrder,
stably ordered by TabOrder. The route reader validates the closed
measured scheme/item/header/addressing framing and retains each
original flowchart body unchanged.

## Frozen native controls

The four saved combined Coverage native controls (both 8.3.27.2214
and 8.5.1.1529, English and Russian infobase) each declare:

- 17 business processes and 14 tasks, including one four-field
  addressed task and one managed direct-envelope Task form;
- 48 physical relations (34 process/route-point and 14 task);
- six flowchart bodies with 21 generated route-point seed rows;
- no other own members, nonempty task addressing register, or
  indexed common attribute applications.

Their locale-independent metadata, schema and seed facts are identical
within each profile. The independent audit
`business-task-combined-audit-v1.json` has SHA-256
`65ed932553f8e7bd6e85e5fd5a5aee610b716739940280751a42b2a49f09179b`
and includes frozen snapshot/source hashes, per-owner allocation,
schema, physical definitions, generated slots, family type sets,
names, inverse service properties, XDTO and route-point data.

The backend-neutral relation generator was independently replayed
against these native DBNames and the pinned source properties:
all 192 of 192 raw native DBSchema relation entries matched exactly.
This tests the complete relation entries, not merely the field or table
counts. The saved read-only harness and command log are
`business-task-native-schema-replay-20261203.rs` and
`business-task-native-schema-replay-v1.log`.

The native raw staged .7 bodies were decoded independently without
altering them: 24/24 complete flowcharts, 84/84 deterministic seed rows.
The same read-only replay validated all four native direct Task Form
envelopes (rejecting them as versioned-owned-form envelopes).
The harness/log are `business-task-native-route-replay-20261203.rs`
and `business-task-native-route-replay-v1.log`.
The raw flowchart terminal counter differs from the item count in
four of the six controls; it is separately admitted as the measured
n or n+1 value, not used as an item count. Activity addressing
references are bound to the process's declared Task.

The descriptor audit using the pinned full source compiler originally
matched 94/128 native BP/Task/Form descriptors exactly. The remaining
34 Task rows differed only in two stored nil-layout UUID positions
which the native XML projection does not expose. Their exact treatment
requires a separate schema-owned comparison proof; arbitrary hidden
fields are not ignored.

## Source regressions and gate

Red commit `02d1cb9ff2fc1120b51c01cd913e3034c346f9f2`:
both plain and route/address first-publication tests failed precisely
at unimplemented BusinessProcess. The green regression includes
the complete pinned 17/14 owner families on both profiles, checks
all family relation counts, number and description widths, singleton
and composite inverse shapes, exact representative route seed order,
addressing indexes and the generated route-point reference type set.
The malformed flowchart count, duplicate typed point UUID and
unknown item kind are refused. The measured n+1 trailer preserves
the exact generated seeds.

The physical-adapter policy delta is limited to two new zero-occurrence
sources and a central XDTO XML serialization fingerprint
`c0a1d051c0d3958da8939495a5d4e3d0bd9c9293e3caafadcafd0097198c6d38`;
all historical occurrences remain.

## Boundary

This is not a claim that arbitrary BusinessProcess/Task families or
the entire #817 acceptance are complete. The admitted raw flowchart
visual layouts are the measured stock colors, AutoFont, empty
picture and inline GIF envelopes, point kinds Start, Completion,
Condition, Activity and Processing, and nondecorative connections.
Other graphical item/picture/font shapes, other own members, mapped
or indexed addressing attributes, nonempty addressing registers,
number policies and arbitrary update/DDL restructuring need their
own evidence. No new native or own File/SQL database writes have
been performed for this slice. Complete integrated cache byte order
and live MSSQL/PostgreSQL apply still require verification.
