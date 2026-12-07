# Selected ordinary import files (#881), 2026-12-06

Base: `1f1248d0356417c808da520be77314bf83422ad0`. The retained native behavior
contract is [import-files.md](import-files.md). This evidence is for the narrow
ordinary existing-module/owner increment, not every metadata family.

## Reproduction and results

RED before implementing File: the public CLI completed own create, import and
first apply of the tiny ordinary fixture on 8.3.27.2214, then refused `config
import files --db-path` (exit 1, explicit unimplemented backend). RED for PG:
even an all-missing `--partial` request failed with the explicit unsupported
PostgreSQL route, before connecting. Both became GREEN.

`cargo test --locked -p ibcmd-rs --test integration import_files --no-default-features`
passed 6/6, including the existing MSSQL offline selected-import cases, public
selection-before-connection checks, and two new tests. Both 8.3.27.2214 and
8.5.1.1529 run own File create/import/first apply, then actual sparse
`config import files`, own staged export and exact Config/backup comparison.
Body-only import produces five logical rows (owner unchanged, body, root,
version, versions), changes only the selected owner/body object generation
entries (and applicable service stamps), leaves the
unselected source descriptor edit out, refuses wrong owner and an occupied
stage, and leaves both stages unchanged on the all-missing partial no-op. A
listed CommonModule descriptor expands its body and both round-trip.

The same test drives the public PostgreSQL CLI against a synthetic loopback
endpoint using the exact own File preimages on both profiles: one successful
ordinary selected stage, one accepted native-style uncounted inventory tail,
invalid count, nil generation, signed root, nonordinary relation, occupied
stage, false COPY count, wrong postimage, and COMMIT acknowledged as ROLLBACK.
All DML is the one expected ConfigSave COPY, with owner/body/root/version bytes
equal to that profile's File delta. The versions tail is preserved, the
remaining cases refuse without DML or without successful COMMIT as applicable.
No live SQL, native tools, or actual application database was used.

`cargo test --locked -p ibcmd-config-apply --test snapshot --test postgres_snapshot_protocol`
passed 13 snapshot and 21 protocol tests. The held-source comparer regression
(`mssql::stage_guard::tests::held_selection_compares_original_bytes_not_a_reopened_source_path`)
passed 1/1; it alters a disposable source after capture and proves the guard
compares the held bytes, not the replacement path.

`cargo clippy --locked -p ibcmd-config-apply --lib --tests -- -D warnings`
passed. Physical-adapter policy and self-tests, formatting, and OpenSpec 1.6.0
strict validation passed. The policy baseline retains every historical record and
adds only one empty record for the new PostgreSQL publication module.

## Limitations

No result here establishes live PostgreSQL parity, arbitrary selected
descriptors, new objects/bodies, deletion, accumulated ConfigSave deltas,
dynamic or signed configuration generations, or automatic apply. These need
their own evidence; no fallback to native executables is introduced.
