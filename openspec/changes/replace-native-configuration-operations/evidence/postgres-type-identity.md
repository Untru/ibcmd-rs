# Persistent PostgreSQL row/array identity

The fresh review found that the structural witness captured type annotations
but omitted `typname` and `typnamespace`. Supported `CREATE TYPE` collision
handling moves an existing automatic array type; dropping the temporary
conflicting composite does not restore its old name.

## Persistent counterexample: red to green

Four fresh owned clones of the retained synthetic staged configuration were
used: source/preimage and postimage cases for 8.3.27.2214 and 8.5.1.1150.
No native process, proxy or new 1C cache was used. Every candidate test process
had an empty PATH.

On the old implementation all four regression runs failed as intended:

- Apply admitted `___reference53` and successfully replaced it with
  `__reference53`.
- Recovery admitted the same later persistent drift and discarded it.

The corrected reader retains exact row/array type names, namespace OIDs and
schema names in the serialized physical facts. Generated-name witnesses may
normalize names only after checking the raw identity against the unconflicted
backend candidate and the actual relation name/namespace. Raw identities
remain in preimage bindings and full postimage equality. Publication reads
back the final identities and requires the same canonical proof and complete
normalized metadata equality before sealing them.

This increment refuses a displaced identity before replacing its source
table. It does not pretend to restore an arbitrary array name with unsupported
`ALTER TYPE` syntax. A later drift also refuses before destructive recovery.
After fixture cleanup through supported table renames, normal apply/recovery
restores names, namespace, full configuration and physical definitions, while
preserving unrelated control/case-distinct relation data. All four corrected
live runs passed.

The canonical first candidate uses PostgreSQL's own identifier clipping:
`('_' || relname)::name::text`. This follows
[makeArrayTypeName/RenameTypeInternal](https://github.com/postgres/postgres/blob/REL_18_STABLE/src/backend/catalog/pg_type.c#L718)
and [namein](https://github.com/postgres/postgres/blob/REL_18_STABLE/src/backend/utils/adt/name.c#L44).
The collision is implemented by
[DefineCompositeType](https://github.com/postgres/postgres/blob/REL_18_STABLE/src/backend/commands/typecmds.c#L2467).
The rule was measured independently on the owned PostgreSQL server for quoted
mixed case/Unicode, a 63-byte ASCII name and a 63-byte Cyrillic name. All
matched actual generated names; the latter array name used 62 bytes at a
multibyte boundary. The measurement's DDL was rolled back.

The package has 271 passing ordinary tests, with eight database-dependent
opt-ins excluded from that ordinary run. The two new opt-ins were run
explicitly on both profiles. Narrow `xtask check` passed four steps, including
workspace-crate clippy and root compilation. The policy's existing 16
catalog-module fingerprints and every baseline record remain unchanged.
Strict OpenSpec passed. The prior component's full 527-test root integration
was not repeated because this follow-up changes no root interface.

Older unreleased structural packs without type identities cannot prove exact
restoration and are refused. Existing first/body recovery paths do not use
the structural shape and retain their format contract.

## Separate concurrent-catalog gap remains open

This is the historical boundary of the type-identity-only increment. The
subsequent [catalog guard evidence](postgres-catalog-guard.md) records the
separate protected-snapshot implementation and its capability requirements.

A rollback-only probe on another owned clone established a further boundary:
an ACCESS EXCLUSIVE application-table lock does not block the supported type
collision. A serializable transaction still reads its older `pg_type`
snapshot, and its later DROP can succeed without a serialization failure.
Rolling that DROP back preserves the other session's committed displaced
identity. This is a real catalog TOCTOU counterexample, not a claim that the
persistent-name fix solves concurrent system-catalog mutation.

An explicit catalog-lock capability/profile is still under architecture review.
PostgreSQL documents that the relevant strong
[LOCK mode requires additional relation privileges](https://www.postgresql.org/docs/18/sql-lock.html#SQL-LOCK-NOTES),
and that repeatable/serializable transactions must lock before their first
SELECT. This component grants no privileges and makes no silent role change.
It does not claim the overall #817 concurrent-publication acceptance complete.

The separate immutable local receipt binds the source/test binaries and all
four red/green logs, native name-clipping measurement, narrow checks and the
concurrent-catalog probe. Original native references were not changed.
