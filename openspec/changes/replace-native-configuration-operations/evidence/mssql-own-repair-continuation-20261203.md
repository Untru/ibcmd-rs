# Native-free SQL Server repair and continuation — exact sealed candidate (#817)

Candidate `26322258d0a63485b917dcc0957e77acccf45881`, clean build, executable
SHA-256 `ce34512ea55ce1dc4d1b2b4cb676d642be6a69bf8a3046dac2837f8877e9aa2d`.
Both real native Status 200 inputs were restored from the frozen, checksum-
verified disposable backup witnesses documented in
[`mssql-native-repair-20261203.md`](mssql-native-repair-20261203.md).
Before the candidate was started, the full restored row and physical
catalogue snapshots were compared to the exact native interrupted snapshots.
The candidate ran with empty PATH, no native platform environment variables
and an empty per-run platform-data directory. The native application oracle
was frozen before these measurements; no native executable was needed for the
candidate repair/continuation, check, export or repeated apply.

Commands against each fresh owned SQL Server database, with explicit exact
platform mode and trusted local test connection:

```text
ibcmd-rs infobase config repair --dbms=MSSQLServer ... --platform=<build>
ibcmd-rs infobase config check --dbms=MSSQLServer ... --platform=<build>
ibcmd-rs infobase config apply --dbms=MSSQLServer ... --platform=<build> --dynamic=disable --force
ibcmd-rs infobase config check --dbms=MSSQLServer ... --platform=<build>
ibcmd-rs infobase config export --dbms=MSSQLServer ... --platform=<build> <new-output-directory>
ibcmd-rs infobase config apply --dbms=MSSQLServer ... --platform=<build> --dynamic=disable --force
```

## Actual completed Status 200 recovery and continuation (default mode)

| Measurement | 8.3.27.2214 | 8.5.1.1529 |
|---|---:|---:|
| Repair/check-repaired/apply/check/export/repeat exit | all 0 | all 0 |
| Exact complete native repaired raw rows and catalogue | yes | yes |
| Removed native pending tables | 341 | 358 |
| Exported files equal byte for byte | 2,627/2,627 | 4,411/4,411 |
| Missing/extra/changed exported files | 0/0/0 | 0/0/0 |
| DBSchema and SchemaStorage physical bytes equal native | yes | yes |
| Complete applied table definitions | 413/413 | 430/430 |
| Complete applied column definitions | 2,736/2,736 | 2,854/2,854 |
| Complete applied index definitions, options and column order | 1,179/1,179 | 1,226/1,226 |
| Complete applied schema objects | 230/230 | 240/240 |
| Config logical body parts equal, ConfigSave empty | 2,614/2,614; yes | 4,382/4,382; yes |
| Repeated apply complete raw rows and catalogue unchanged | yes | yes |
| Native-free repair time on test machine (seconds) | 85.279 | 83.293 |
| Native-free continuation apply time (seconds) | 84.671 | 95.943 |

Catalogue equality normalizes only instance-specific object IDs and
auto-generated primary-key names; compared columns, named indexes and their
definitions/options, order and constraints are exact. Complete repair equality
uses the original raw physical rows, including all timestamps, attributes,
parts, payload bytes and physical catalogue identity across the same restored
preimage. This is stronger than the continuation cross-instance comparison,
where a fresh native apply legitimately allocates different generation values.

The complete applied physical row counts agree except Params: native has
25 rows and the candidate 23. Native emits two opaque instance `.ui` records
which the portable writer does not fabricate. Four logical Params values
remain different (`DBNamesVersion-DBNames`, `ibparams.inf`, `locale.inf`,
`siVersions`); Files has the same twelve names, with differences only in
`CAS_GC_Info`, `MobileVersions.dat`, and `extd_props_cached/gc.mrk` (fresh
generation/clock services). Generated initial Node, predefined job and
core instance records also retain their measured fresh-value distinctions.
These are **not** claimed byte-identical across separate publications. All the
configuration source files, Config logical rows, schema and physical structure
are exact; the repeated own apply changes none of its physical rows.

## Immutable receipts and tree hashes

| Receipt | 8.3.27.2214 | 8.5.1.1529 |
|---|---|---|
| Candidate raw continuation manifest SHA-256 | `e52979510a013f7cc3a9889f25e8b4136f2ceb5146a898a0fe20f3565e032566` | `e030fd93fc7dd2a61dcc095fd624bf87f4e538eed269b6ad7051d965c62859b3` |
| Native continuation manifest SHA-256 | `ecd0667e390b344ed2db5940d2ba0d91d0cb702d9eec1c52523f30c17ad77e1d` | `7d431355e4587f39b702cf91f7faaaa708f8fc5070706c706a5e0e5aad54de00` |
| Both native and candidate complete export-tree SHA-256 | `d90d7a4aee7aaa00f44d9e31c94da6eaa49b0b863c11048830a5b659a484cee5` | `1533fdbd2f11c9ed8d3bd02f80e2fc16558e1e6a1ecabc79a2d00837cb128bd5` |

Tree hash: SHA-256 of the compact canonical UTF-8 JSON map from sorted relative
file paths to each file's SHA-256 (no path exclusions). All raw row/catalogue
snapshots, operation logs, and native/own source trees are retained in the
laboratory, not committed. Both exact disposable databases were dropped after
the final snapshot with fresh database/storage identity verification.

This evidence seals the two actual default-mode Status 200 candidate
continuations only. Additional candidate flag and negative matrices must be
reported from their own completed receipts; late Status 400/500 semantics
remain outside this claim.
