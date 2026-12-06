# Declared Catalog/Document members (#886)

## Scope and ancestry

Base `af1c4d1ec7ef8fadfdbfbac5fa52a75eb41de9e8`. Recover the measured
inline-member portion of `8e480c787f11dedc1bafe67b3c7120e935951214`, with
only the first-allocation phase from `e03700050c2e91efcca66a580229f887eaf4e2c7`.
Do not replace the current exact staged inventory, physical preimage,
profile admission or backend publication guards. The same first planner
still supplies File, PostgreSQL and MSSQL.

Initial classes bind when the first registry record uses them. All main
tables receive DBNames before each owner's own attributes and its sections
(VT, LineNo, section attributes); incremental allocation remains separate.
The schema-owned descriptor layout validates the complete collection census
and exact inline envelopes before assigning names. The independent name
index and member cache reader must agree on the entire nested UUID/qualified
name census, all identities remain unique, and unadmitted adoption/owned
metadata state is refused. The typed line-number length controls both
physical schema precision and the XDTO row bound; malformed modern values
cannot silently become a legacy default. Explicit measured reference
indexes retain their typed definitions. Automatic document-reference
indexing and other unmeasured cohorts remain a refusal, not a fabricated
schema.

## Failing-first and generated evidence

After canonicalizing the clean-room XML generator, the permanent actual CLI
test reached successful checked import and staged export on the unchanged
base, then failed with:

    [ERROR] nested metadata is outside the first-application scope

The repaired test performs own create → checked XML import → apply →
export → repeat and own CF save → create → load → apply → export → repeat,
on 8.3.27.2214 and 8.5.1.1529. Each first publication has four empty new
physical tables, valid indexes and the declared line precision, and leaves
ConfigSave empty. The XML path preserves an independently created indexed
control row and exact original backup; repeat preserves the published file
and backup byte-for-byte. The CF and XML paths have identical DBNames and
all sixteen inflated SI cache bodies. Their source trees match apart from
the expected ConfigDumpInfo generation information. No external platform
executable is available to these CLI tests.

`bootstrap` tests cover all documented 5–9 line precisions and XDTO upper
bounds on both profiles, builtins, composite and cross-reference types, the
same planned SQL Server and PostgreSQL table/index definitions, all mains
allocated before members, registry parent identity, invalid counts and
adoption state, duplicated member identity, unresolved references and
unmeasured automatic indexes. The `first_publication` test uses genuine
File/PG/MSSQL timestamp variants in the portable plan and compares identical
schema/table models while preserving exact source and unrelated state,
requiring the held source preimage before publication.

## Existing independent measurements

Historical evidence at
`8e480c787f11dedc1bafe67b3c7120e935951214:openspec/changes/replace-native-configuration-operations/evidence/initial-object-members.md`
records the retained synthetic native File 8.3.27 DBNames, all sixteen SI
bodies and both metadata schema entries as equal, and per-object exact
Catalog schema entries for PostgreSQL on 8.3.27 and 8.5.1. The historical
File input SHA-256 is
`2825018be34981bfae2c1bbdeae490b5c59babc90991bfa270d4b734e0595f6f`.
That measurement did not have a same-File native before-state or complete
8.5 section/Document service parity, and the PostgreSQL references also
contained owned forms. These are inherited measurements, not fresh live
platform runs. The independent generated File and SQL-plan tests here
do not claim live SQL execution or full native parity.

The baseline retains every existing record, adding only empty registrations
for the two new schema-owned files. The shared XDTO reference-property
formatter avoids adding a new XML-policy exception.

## Verification on Rust 1.95.0

| Command | Result |
|---|---|
| `cargo test --locked -p ibcmd-rs --test integration file_infobase::own_file_first_apply --no-default-features` | 3 passed, including new XML/CF cycles on both profiles |
| `cargo test --locked -p ibcmd-restructure-engine --test bootstrap` | 32 passed |
| `cargo test --locked -p ibcmd-restructure-engine --lib` | 165 passed, 3 pre-existing opt-in native evidence tests ignored |
| `cargo test --locked -p ibcmd-restructure --lib descriptor` | 2 passed |
| `cargo test --locked -p ibcmd-metadata-model --lib` | 91 passed |
| `cargo test --locked -p ibcmd-config-apply --test first_publication` | 5 passed |
| `cargo test --locked -p ibcmd-config-apply --test snapshot --test file_snapshot --test postgres_snapshot_protocol` | 14 + 18 + 22 passed |
| `cargo clippy --locked -p ibcmd-restructure -p ibcmd-metadata-model -p ibcmd-restructure-engine -p ibcmd-config-apply --all-targets -- -D warnings` | passed |
| Physical-adapter guard and selftests; OpenSpec 1.6.0 strict | passed |

The first metadata unit run missed unrelated register/type test inputs
because only six pinned fixture blobs were present; all 91 tests passed
after extracting nine more exact pinned XML blobs. No full fixture clone
or generated corpus was created. The complete combined CI and independent
review remain integration gates.
