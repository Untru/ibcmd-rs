# Tasks

- [x] 1. Reproduce both full-import failures and the unchanged control on each build with the synthetic inputs from #1513.
- [x] 2. Verify the complete File seed mapping at creation and first apply. Test that an existing mismatch reports the table and both numbers before any write (#1513).
- [x] 3. Compare held and target storage for CodeLength 9 to 11 and LevelCount 2 to 3 separately, including fields, indexes and service dependencies (#1513).
- [x] 4. Implement only proven File transitions under the existing publication guard. Check populated data and refusal of unsafe or mixed edits (#1513).
- [ ] 5. Record six separate build and property results, including active CF readback, pending state, preserved data, backup and repeat apply. List limitations separately (#1513).
- [ ] 6. Run targeted tests, strict OpenSpec validation, local CI and independent review. Attach reproducible commands and results to the PR for #1513.

## File library evidence

Run `cargo test --locked -p ibcmd-config-apply --test catalog_existing_file`
and `cargo test --locked -p ibcmd-config-apply --lib -- catalog_property::`
with the pinned fixture submodule. Each test in `flat_properties` covers
8.3.27.2214, 8.5.1.1150 and 8.5.1.1529. Both positive edits preserve two
records, the catalog identity, DBNames and cache bodies. The assertions check
the new cache epoch, active descriptor, empty stage, backup and repeat apply.
Only CodeLength rebuilds the table and its code index. Shortening, mixed
edits and missing exact targets leave the database and backup intact.

These cases use a flat catalog with the level limit disabled. They do not
measure hierarchical moves, active CF readback or native platform parity.

The creation controls `file_seed_system_numbers_ru` and
`file_seed_system_numbers_en` compare the initial ledger and schema.
The `ru_seed_keeps_system_allocations_across_first_apply_and_widening`
case checks the Russian seed's retained allocations and new Reference
on all three builds. Its negative counterpart reproduces the old shared
ledger override before first apply. The next width edit must report
STTSettings 1 versus 45 and preserve the File image, stage and backup.

The incoming reference control checks that a product still resolves to
the same unit after its code width grows from 9 to 11. A separate group
and child control verifies refusal of a hierarchical level edit without
changing the database, stage or backup. Both run on all three profiles.
The refusal does not establish support for hierarchical restructuring.
