# Retained Enum reduction and File data conversion (#817)

The change extends the previously verified ordinal and additive membership
projection. It binds old and new raw value records, the retained physical
identities, owner/class registry, XDTO cache and generated rows. Reduction
converts application references through the published DBSchema, not through
an untyped search for UUID-shaped bytes. See [the design and platform storage
references](../design-existing-enum-order.md#reduction-and-reference-conversion).

## Failing tests and focused verification

- `cargo test --locked -p ibcmd-restructure-engine --test bootstrap enumerations::`:
  the independent reduction projection failed before implementation with
  `Enum transition removes a retained value or changes its metadata`.
  Red log SHA-256 `af134d29a1f9c405114ece9dfe8e1e9e5442dda59736a36c0dd7095aab4d8ade`.
  After the reduction projection, 13 focused tests passed; the test covers
  removing a value while preserving and reordering remaining values, and
  reducing the set to empty. Log SHA-256
  `0e4275dd4adc306a574b40788e4f71a2b77d8fb21d26b113232e731fa297a868`.
- `cargo test --locked -p ibcmd-rs --test integration
  file_infobase::own_file_existing_enum_reduction_migrates_typed_references
  --no-default-features`: the previously accepted composite Constant types
  failed retained compilation with `only single-type Constant values are
  supported, got 2 types`. Red log SHA-256
  `fcebfa1a473f74939296766d2f883f0c22541b57df33b0a78bda9cc5ad7efc83`.
  The independent CF export omitted `Constants/Scalar.xml` before the
  common codec fix (red log SHA-256
  `a7cca7342ead260f709c35627fc81ba3147f123ad514818883798493f9c6c0c1`).
  After the retained compiler and CF/XML codec fixes, the full File cycle
  passed (one test covering both 8.3.27.2214 and 8.5.1.1529). Log SHA-256
  `21bd9148412004d467fcb7f5e11d8c128b9d14cbf9ec7cc4bd6ea895941657ea`.
- `cargo test --locked -p ibcmd-xml metadata::constant::`: 11 passed,
  including mixed primitive/reference types and native qualifier order on
  both XML profiles. Log SHA-256
  `db644b5e5930deed6cb4aab8eab95aa9c3ca885bd74c0bcfe452d1fbd02bca32`.

The small clean-room File fixture has two enumerations and six constants.
It writes real typed application reference rows, exports CF and XML,
imports an edited complete source tree, applies it, checks the typed empty
reference and Undefined conversions, checks retained and unrelated values,
verifies exact generated ordinal rows/indexes, and compares roundtrip XML.
The previous generation is byte-exact and is inspected as a fresh
disposable File database. Repeating the resulting apply is a no-op. No
native executable is called.

## Integrated local gate

`cargo xtask check --base 91e6404a2` passed all 9 steps (format, workspace
clippy, root compilation and the following test suites).

| Suite | Passed | Failed |
| --- | ---: | ---: |
| ibcmd-config-apply | 485 | 0 |
| ibcmd-dump | 1367 | 0 |
| ibcmd-restructure | 67 | 0 |
| ibcmd-restructure-engine | 448 | 0 |
| ibcmd-xml | 400 | 0 |
| File integration | 80 | 0 |
| Total | 2847 | 0 |

Integrated log SHA-256
`e279580a48e45c992bdece638818c18589a76e6099e666de82f29f9b315139ac`.
The physical adapter guard and its self-tests passed; its only census
change is a new file with zero guarded occurrences, preserving all 485
previous entries. `openspec validate ... --strict --no-interactive` passed.
Additional `cf_export::` suite: 4 passed, log SHA-256
`d0b4557b682baa951d23453d8768ee02c70bc860fb9a385df2b08d14fc2572c9`.

## Scope and limitations

| Backend | 8.3.27.2214 | 8.5.1.1529 |
| --- | --- | --- |
| File | verified on authored populated fixture | verified on authored populated fixture |
| PostgreSQL | deletion remains refused | deletion remains refused |
| MSSQL | deletion remains refused | deletion remains refused |

The SQL executors retain their explicit refusal until dependent application
record preimages, transactional conversion and the sealed inverse are
implemented and verified. The shared projection does not by itself prove
SQL publication, byte parity with a native reduction of a real database,
or arbitrary mixed structural changes. The parent Enum lifecycle and
#817 remain open.
