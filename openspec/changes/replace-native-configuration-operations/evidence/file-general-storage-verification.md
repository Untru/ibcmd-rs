# General File storage substrate — #817

This increment supplies physical operations for the shared apply executor;
it does not enable File apply or close its acceptance criteria.

## API

`FileDb::rows` and `WriteSession::rows` return `Row = Vec<Cell>` in schema
field order. `Cell` represents NULL, binary, boolean, exact decimal text,
UTF-16 strings, packed timestamps and the complete 16-byte row version.
Physical RV fields precede the remaining schema fields. Decimal values are
canonicalized without floating point and fixed strings lose padding.

`Mutation::{Config, Rows, Define, Drop}` is submitted to
`WriteSession::{mutate, mutate_guarded}`. `Define` replaces a table definition
and requires the caller to supply all migrated records explicitly. The
configuration wrappers use that same publication path. CONFIG-family
definitions remain fixed and their rows use `Config`, preserving the
existing complete header, index-key and logical uniqueness checks.

The writer builds one private generation, including root table descriptions,
all records, blobs and index trees. It checks disjoint page ownership,
unmodified original pages, every requested definition/record/index after the
last write, and the existing descriptor, path and permission conditions.
The backup is the complete pre-batch file. Failure before publication retains
both the original and a previous backup.

## Checks

- Failing first: `cargo test --locked -p ibcmd-filedb --test general_tables`
  failed with E0432/E0599 for the absent generic API.
- `cargo test --locked -p ibcmd-filedb`: 34 unit, 7 general-table, 16 native
  fixture and 7 Windows publication tests passed; 0 failed or ignored.
- `cargo clippy --locked -p ibcmd-filedb --all-targets -- -D warnings`: passed.
- `cargo fmt -p ibcmd-filedb`: completed; the integrated branch must still
  run its normal affected checks and full merge gate.

The seven general-table tests read and verify every table of the repository's
native synthetic tiny fixture; publish CONFIGSAVE, DBSCHEMA and SCHEMASTORAGE
together; create a 1,200-row table with two indexes and duplicate nonunique
keys; redefine and drop it; preserve NULL, signed 30-digit decimals, Unicode,
timestamps and row versions; and reject a later invalid field, unique-key
collision, duplicate target and final publication guard.

## Evidence and remaining work

DBSCHEMA's image field and SCHEMASTORAGE's two N(10) fields, three images and
six-byte numeric index are read from the existing synthetic native fixture.
The established CONFIG key encoder remains authoritative for measured CI
strings. The nullable-field marker (zero means NULL), raw fixed-binary/date
sort values and decimal signed-magnitude/ten's-complement distinction were
cross-checked against the primary format reader
[`Field.cpp`](https://github.com/e8tools/tool1cd/blob/f4f4206ac423dd260f083c2c9725ae3cb188dc93/src/tool1cd/Field.cpp)
and [`FieldType.cpp`](https://github.com/e8tools/tool1cd/blob/f4f4206ac423dd260f083c2c9725ae3cb188dc93/src/tool1cd/FieldType.cpp).
No third-party code or dependency was incorporated.

Nonempty nullable indexes, case-sensitive string indexes and strings outside
the existing measured collation repertoire still require format evidence and
implementation; they are refused before publication. Table definition changes
allocate new objects conservatively; dropping/replacing a definition leaves
the old objects unreferenced rather than reclaiming them through an unmeasured
free-page allocator. Neither a real platform reopen of the new general tables
nor Linux execution was run in this increment. The full apply, allocator and
backend acceptance work remains open.

## Independent component review corrections

The fresh reviewer reproduced a reserved-name alias (`config` beside `CONFIG`)
and an unsupported binary index prefix whose full-width key was silently
published. Two regression tests failed for those exact reasons before the
fix. Reserved CONFIG-family names are now compared without case, aliases of
existing native tables are refused, and index prefix lengths are validated
before mutation and during verification, including empty indexes.

After the corrections, `cargo test --locked -p ibcmd-filedb` passed all
66 tests: 34 unit, nine general-table, 16 native-fixture and seven Windows
tests. All-target crate clippy with warnings denied passed.

The physical-adapter policy guard initially rejected the two new snapshot
modules as unregistered. Both were independently scanned with zero policy
occurrences. Only their empty file entries were added; every existing
baseline file and occurrence record was preserved exactly. The mandatory
guard then passed. The complete apply and final integrated CI remain open.

## Scoped extraction (#860)

Both original storage commits are retained. Against the parent artifact,
the general-table suite failed first because the typed `Cell`, `Mutation`,
`TableDefinition` and row APIs were absent (E0432/E0599). An independent
readback regression created a tiny synthetic nonunique index with duplicate
keys; with a unique declaration supplied only in memory, the old verifier
returned `Ok(2)`. Verification now rejects duplicate live unique keys even
when their key/record pairs match exactly. The writer already rejected
duplicate unique keys in its tree builder. This adds no new storage encoding
or write admission; no native platform or live database is involved.

On the integrated Windows worktree, `cargo test --locked --offline -p
ibcmd-filedb` passed 67 tests (35 unit, nine general-table, 16 native-fixture,
seven Windows). All-target crate Clippy with `-D warnings`, workspace format
check, physical-adapter policy guard, and strict validation of the existing
OpenSpec change passed. The parent policy baseline is unchanged. Full
integrated CI and real platform reopen remain separate acceptance gates.

The separate component review found four additional failures. On
`f160b5a3c`, the test-only change produced 35 passing and four failing unit
tests: empty incompatible key widths and shared index descriptors returned
`Ok(0)`, malformed stored decimal precision caused `attempt to subtract with
overflow`, and an unknown nullable flag passed the replacement guard. The
general verifier now checks each physical descriptor's width and claims every
descriptor/tree page under one index-object owner map. A general mutation
validates its existing targeted descriptor before creating a work file;
ambiguous sections/flags are not normalized, and `Rows` validates the parsed
schema before doing record arithmetic. The legacy read-only descriptor and
CONFIG-family reader paths are unchanged. The synthetic checks exercise
shared descriptor or root pages, valid optional sections, and byte-identical
original and backup on a malformed stored definition.

The final scoped Windows run passed 71 tests (39 unit, nine general-table,
16 native-fixture, seven Windows) and all-target crate Clippy with warnings
denied. No live SQL write, native program reopen, or new backend write
admission is claimed.
