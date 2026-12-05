# Existing EDS appended Table Field: live SQL replay (#817)

The retained `ExternalDataSource.CovNestedEDS_Full.Table.CovTable`
generated control adds one inline Field to the previously published Table.
The new runner mode in `tools/own-eds-managed-forms-sql.py` uses the two
immutable synthetic File controls from
[the existing EDS append evidence](nested-eds-existing-change-red-20261203.md).
It checks the previous File replay receipt, the frozen input database hash,
the independent native apply receipt/snapshot hash and the entire target XML
census. Only the one measured Table descriptor differs from the initial
29-file source tree (excluding `ConfigDumpInfo.xml`). It makes no external
data-source connection and runs no native configuration executable.

The candidate is the sealed `85693825438881e816df18f7195819c69b8eb357`
build, dirty=false, executable SHA-256
`5953153e21d1228d59d77038af5ef5e72b7a15241d10a2a1af12dfd1e470ceba`.
Each case creates a new, uniquely named disposable SQL database on the
owned lab instance and imports the canonical source exported from a copy
of the frozen File seed. It then imports the measured updated XML, proves
that only ConfigSave changed during import, applies and reads back the
complete catalog and service/nonservice table snapshots. On success the
single owner EDB body must match the complete independently retained native
inflated body; all eleven other EDB owner rows and DBNames must remain exact.
Both Registry and XDTO must change. The exported 29 source files must
match the measured input byte-for-byte, the complete ConfigDumpInfo
identity census must preserve every old entry and add exactly the measured
Field UUID, and a subsequent apply must leave the entire SQL snapshot
unchanged. This is not a claim that the changed Registry/XDTO cache bytes
equal an independent native SQL postimage.

| Backend | Runtime | Actual append | Steps | Cleanup |
| --- | --- | --- | ---: | --- |
| PostgreSQL | 8.3.27.2214 | Pass | 52 | Verified |
| PostgreSQL | 8.5.1.1529 | Pass | 52 | Verified |
| MSSQL | 8.3.27.2214 | Pass | 38 | Verified |
| MSSQL | 8.5.1.1529 | Refused, exact staged preimage | 31 | Verified |

The exact MSSQL 8.5 refusal is `capability
mssql.config.apply.existing-eds is not declared for platform profile
platform-8.5.1.1529`. The initial import/apply/export and the subsequent
append import all succeeded. The live apply refused before any DB mutation;
the full raw table and catalog comparison verified unchanged state. No
profile flag, admission guard, threshold or mandatory verification was
relaxed. The pre-existing native SQL qualification obligation remains open;
the File controls alone do not prove it. Removing the appended field,
arbitrary field changes and external-source operation are separate scopes.

Reproduction: run `python -B tools/own-eds-managed-forms-sql.py --scenario
append-field --binary <sealed.exe> --binary-sha256 <sha256> --commit
<commit>` for a read-only preflight; it binds all four cases and checks the
space reserve. Add `--backend postgres --profile 8.3.27.2214`, `--backend
mssql`, or `--backend postgres --profile 8.5.1.1529`, then `--execute
--confirm-owned-targets` only on the configured owned lab. The existing
forms mode remains the default. The runner stops the matrix if cleanup
has not been verified; per-case results survive errors.

Aggregate receipts (on the laboratory disk) and SHA-256:

| Run directory | Receipt hash |
| --- | --- |
| `own-eds-append-field-sql-5572f70c49bb4bd9a4020be044de33ad` | `0a3eeb4fbf01cff21a6b8a3d9b3e38a64e2d87f728d81e1a41dfaa4cc49ad876` |
| `own-eds-append-field-sql-86ef87b559ab4d188141c84b2e0a87d5` | `e5fdf33255f6b8469828116fba0253a44920ec8009c52b90da1056fc33a683d9` |
| `own-eds-append-field-sql-403f24dc4d4540879e5259fd29ddbe7c` | `68c7c5cb9cbceba610e799427cab8eb8ebfcb17ece62fe6cf7d8ef7ec05da0e1` |

All four databases were dropped with verified absence before the next case.
All copied File seeds, generated source/export trees, native-free command
data and SQL scratch were removed immediately; 26,455,909 bytes of local
scratch were inventoried and removed, in addition to the dropped database
storage. Zero temporary subdirectories remain in the four case directories.
Only compact manifests, logs and exact SQL readback snapshots remain as
evidence. No previous frozen control or source was modified.
