# Populated File update and recovery (#1206)

## Input and checks

Windows, 2026-12-16. The offline tests build disposable databases from
`tests/fixtures/file-infobase/empty.1CD.gz`. Each change starts with an
applied configuration and existing rows. The module case exports with
`ibcmd-rs`, changes the return value from 42 to 43 and imports the tree
with verification. The structural case uses the existing `CovTemplate`
fixture and stages an additional string attribute alongside `StableText`.

| Profile | Change | CONFIG / CONFIGSAVE rows before | Data checked after reopening |
| --- | --- | --- | --- |
| 8.3.27.2214 | Common module | 7 / 8 | One indexed APPLYCONTROL row, 16 bytes of 0x11 |
| 8.5.1.1529 | Common module | 7 / 8 | Same control and index |
| 8.3.27.2214 | ExtraText | 6 / 7 | Two _Reference53 rows, added field 57 |
| 8.5.1.1529 | ExtraText | 6 / 7 | Two _Reference53 rows, added field 55 |

The two catalog IDs contain 16 bytes of 0x04 and 0x05. Their codes are
`R00` and `R01`, with descriptions `row-0` and `row-1` and original
strings `kept α0` and `kept α1`. The tests compare the full retained cells
and indexes. Separate variants check a new reference to the same catalog
and a second catalog, including its target metadata and empty defaults.

## Automated checks

```sh
cargo test --locked --no-default-features -p ibcmd-rs --test integration file_infobase::own_file_existing_module_apply -- --nocapture
cargo test --locked -p ibcmd-config-apply --test catalog_existing_file existing_catalog_adds_ -- --nocapture
```

With a reader open, a separate CLI process refused the module update for
exclusive access. The database and earlier backup stayed byte-identical.
After releasing the reader, publication succeeded. For both changes the
new backup exactly matched the staged input. Repeating apply left the
published file and backup byte-identical.

For recovery, copy the backup into a different empty directory as
`1Cv8.1CD`. Open the copy, check the pending stage and original data, close
it and apply there. Reopen and compare CONFIG, empty CONFIGSAVE, rows and
indexes with the first publication. For structural updates also compare
field definitions. The two files at the original location stayed unchanged.

## Separate Windows probes

The CLI build identified by `d6e96a548` had SHA-256
`1cbca43bfa51faca0a02ab78a9a37a2c5c5fcad18fb82b902c1586c07cb7052e`.
The engine sources were unchanged at `380dab224`. These local measurements
used the ordinary module and string fixtures above. They are separate from
the automated assertions.

* Plan each staged update with `file::read`, `read_change_context_with_build`
  and `plan_change`. Apply that plan to a copy of the earlier backup with
  a different source snapshot. All four attempts returned
  `File source snapshot changed`. The copy stayed byte-identical and alone
  in its directory.
* In an isolated test process set the cancellation flag with
  `ibcmd_cancel::scope` after planning. All four calls to `apply_plan`
  reported cancellation. The database and backup stayed unchanged, with
  no write artifacts. Reopening confirmed the full snapshot fingerprint
  and retained rows. On clean publication, the previously pending generation
  became active in all four cases.
* For each change and profile, start the command below on two new copies
  of the staged database and its previous backup. Stop only the child
  process as soon as the first copy shows `1Cv8.1CD.ibcmd-rs.tmp` or
  the second shows `1Cv8.1CD.ibcmd-rs.bak.new`. Wait for exit and require
  that the observed file still exists.

```sh
ibcmd-rs infobase config apply --dynamic=disable --platform=<profile> --db-path=<copy>
```

All eight stops left the original database and previous backup byte-identical.
A fresh open returned identical CONFIG, CONFIGSAVE, PARAMS, application rows
and index checks. Retrying in each interrupted directory refused the pending
write artifacts and left every file unchanged. Use an independent clean
copy for recovery. The interval between the database and backup renames
has no reliable external stop point and remains unmeasured. These results
cover File only.
