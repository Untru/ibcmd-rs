# MSSQL complete identical-stage generation admission

Issue #817. The ordinary SQL Server apply previously rejected any reuse of an
active generation, including a complete, byte-identical import with new physical
timestamps. The independent native File controls on both target profiles prove
that this shape is an ordinary header promotion, not a dynamic history operation
or a structural change.

## Frozen compact controls

| Profile | Native experiment manifest SHA-256 | Native `Config` physical rows promoted exactly | Native `ConfigSave` remaining |
|---|---|---:|---:|
| 8.3.27.2214 | `a278d65d9bf8b6f1487f070dcee203cf642a3437bed8aadcf75bf4abfbe99f4b` | 32/32 | 0 |
| 8.5.1.1529 | `331e9850878d53205cfcd423a557a7958dbb8da74a707be1b567c8627f72ef96` | 32/32 | 0 |

The compact 12-owner generated EDS fixture was used, not a typical application
configuration. The oracle rows retain names, part numbers, attributes, sizes,
timestamps and full packed payloads. The stored observations are identified by
their immutable hashes; no private database, configuration, application source,
or raw native row is stored in this repository.

| Profile | `own-unchanged-stage.json` SHA-256 | `own-unchanged-native-applied.json` SHA-256 |
|---|---|---|
| 8.3.27.2214 | `c86fa0cc9bac20a5c1f69bc78483b7f2ada5b7b0486cc6bbea91e3c637941855` | `1279ad5716a8ffa6e036a10c33a7d76575b7c3e689e7c2030efb093a447040a6` |
| 8.5.1.1529 | `eea055ed09a9c99d7854ed9c13faa023660d4f06ad68e6e11da8ce79e5ec8cbf` | `f20e815a9e9b7fb2482450b97b0532744ae168aee445dba2de2c37026cbadd7d` |

The same-generation proof admitted both frozen complete row inventories and
compared the native applied File raw physical `Config` to the stage, excluding
the explicit empty deletion row: all headers, names, attributes and packed
payloads matched. This proves the source classification only, **not** execution
or timestamp representation on SQL Server.

## SQL Server execution boundary

* Require an ordinary, complete active/staged physical part census. Every
  non-clock header and SHA-256 must agree, including the bound complete
  `versions` row and explicit empty deletion list. Sparse, extra, incomplete,
  changed, duplicated, or ambiguous row inventories refuse reused generations.
* Require settled storage, no dynamic generation or service alias, no removal,
  no extension or registration state, no structural plan. The ordinary
  profile/semantic gate remains in force. Historical generation reuse still
  refuses. The version-map parse now uses complete raw DEFLATE and digest-bound
  physical parts without the former fixed inflated-size bound.
* Render the complete expected Config and ConfigSave physical inventories under
  the existing exclusive SQL transaction. Check full binary names/lengths,
  physical headers, byte lengths, and SHA-256 in both directions before any
  publication. Check complete metadata visibility and reject unexpected
  row-security predicates or target callbacks. Recheck alias/registration/
  extension absence. The SQL VALUES batches respect the SQL Server per-statement
  limit without imposing a configuration-size bound.
* Move the stage's physical headers, consume the deletion row, and independently
  prove the whole resulting Config census against the retained staged
  expectation before commit. A precondition or postcondition failure rolls back
  the transaction. The older aggregate/matched-only fingerprint is not this
  proof.
* Allow only the measured SI/mobile epoch alongside header promotion. Every
  known non-version SI payload must stay identical; its headers are recreated,
  while `siVersions` retains Creation and renews its map. MobileVersions uses
  complete physical preimage, exact selected-name guard, ring transition and
  logical-service postcondition/recovery, not a digest-only update that can
  remove newly appeared parts. No EDB or unrelated service write is admitted.

The exact 8.5.1.1529 capability `mssql.config.apply.identical-stage` remains
**undeclared** until a separate native SQL Server oracle, sealed candidate live
replay, and unchanged-on-refusal controls are obtained. No wider existing apply
capability was declared. The existing 8.3.27.2214 ordinary apply capability is
not widened beyond the typed equal-generation proof. A real SQL Server native
and candidate comparison is still required for this change's full acceptance;
the File oracle and generated SQL/unit tests do not replace that comparison.

## Local regression results

The initial narrowly scoped test failed against the previous blanket generation
refusal. After implementation:

* `cargo test --locked -p ibcmd-config-apply --lib same_generation::tests`:
  six permanent tests pass; one explicit external replay is ignored by default.
* `IBCMD_IDENTICAL_STAGE_RECEIPTS=<two local oracle directories separated by
  semicolon> cargo test --locked -p ibcmd-config-apply --lib
  same_generation::tests::replay_saved_native_identical_stages -- --ignored
  --nocapture`: both profiles pass, 32/32 physical parts each.
* `cargo test --locked -p ibcmd-config-apply --lib`: 326 passed, 14 ignored.
* `cargo test --locked -p ibcmd-mssql-live --lib mssql_platform_profile::tests`:
  17 passed.
* `cargo clippy --locked -p ibcmd-config-apply -p ibcmd-mssql-live --lib -- -D
  warnings`: passed.
* `tools/validate-physical-adapter-policy.ps1`: passes; the only new inventory
  entry has zero occurrences.

No additional native process, SQL database, or laboratory cache was created for
this increment. All replay was read-only against frozen compact controls.
