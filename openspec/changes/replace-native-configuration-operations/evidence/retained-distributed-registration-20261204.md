# Retained distributed registration rows

This checkpoint introduces a shared row decision for an otherwise admitted
retained registry, owned Form or owned Template publication. It is not a
general distributed ExchangePlan schema migration. The complete retained
ExchangePlan graph, DBNames/NamesTables, relation definitions, current-node
markers, remote-node identities, registration IDs and historic file-list
keys must be bound. No empty-state inference is made for a populated
register. The previously admitted current-node-only proof remains separate.

The failing-first generated row test refused before the implementation. It
now verifies missing remote pair insertion, existing current and remote
message resets, preservation of historical file-list order including gaps,
new descriptor registration, unrelated rows, idempotent replan, and strict
orphan/duplicate/missing-node/marked-node/current-marker refusals.

For both exact profiles the same actual compiled CommonForm stage is tested
with two remote nodes, a selected registration and a missing remote pair.
The portable plan and the SQL Server registry projection derive the same
row output. Recovery row artifacts rebind the exact Node allocation and
cannot accept a changed own marker. SQL rendering is tied to the retained
stage/removal guard rather than the legacy registration writer.

The actual disposable File test seeds two real Node rows, applies the
generated add and remove stages, observes both registration rows and their
file-list keys, resets a selected message, preserves the complete Node and
other physical tables, and repeats without any file byte changes. Both
8.3.27.2214 and 8.5.1.1529 pass. The original actual current-node-only test
also passes unchanged. The required nullable-key codec has independent
[runtime evidence](retained-distributed-registration-nullable-key-20261204.md).

PostgreSQL and MSSQL executors carry the same exact registration preimage
and postimage; PostgreSQL has a separately versioned inverse artifact and
replans the registration rows against the live source-bound configuration
postimage. SQL Server journals the complete typed row sets and requires a
coordinated rollback backup for committed registration mutation. No live
SQL success is claimed until the separate matrix runs on the integrated
candidate.

The own-only compact SQL runner (`tools/own-distributed-registration-sql.py`)
has passed a real source-only run on both profiles using sealed candidate
`6a180047465f4ef2cfa6854b5aa75520618dbb99` and fixture pin `0b42ad11`;
aggregate receipt SHA-256
`d16a5adb28462c40370b3895a15cd31575547844a53499a701b1cf94dfb65f32`.
That run created no SQL databases. The actual SQL matrix includes seeded
remote nodes, add/remove, selected and missing registration, marked-node
refusal, rollback/recovery, reapplication, exact XML and repeat.
