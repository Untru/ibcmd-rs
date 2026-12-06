# Ordinary CF database-load extraction — #877

The extraction uses the historical behavior from `02f60014e`, `13664e2c9`,
`3a3e87f1d` and their failing-first tests on foundation
`1558934ec535e770572d38f02e7c416d94c68ff2`. The preceding native archive/count
measurement documents remain historical evidence. Here a complete measured
ordinary inventory is required before staging; the previous historical
converter's fallback for unbound, correctly counted maps is not a successful
normal load path. Strict database row framing and the existing bounded
script-only compatibility interface are retained.

## Failing first

On the foundation, the two actual File CLI tests were run without any native
tool in PATH:

```
cargo test --locked --offline -p ibcmd-rs --test integration file_infobase::ordinary_cf_load_ --no-default-features -- --test-threads=2
```

Both failed before implementation:

- A native `tiny.cf` was staged but its complete database inventory was
  missing `["root", "version", "versions"]` identities.
- A valid clean-room high-compression CommonModule body was rejected at
  `decoded payload ratio 1196032/5938 exceeds the configured maximum 200:1`.

## Scope and observed result

Normal archive intake uses the existing `Source` packed reader and complete
raw-DEFLATE verification with cooperative checks rather than materializing
every inflated non-service row. Root identity is bound to the named ordinary
Configuration descriptor; root and version envelopes and the exact physical
version-map inventory are validated before staging. The strict conversion
preserves the archive generation and counted identities, gives zero to the
two measured trailing unconsumed identities if present, completes embedded
`root`/`version` identities and renews `versions`. Existing physical row name
spelling is retained, and case-colliding inventories are refused. All other
packed rows remain identical; an archived `deleted` list is replaced by the
actual destination's list. The File/PG part builder uses checked representable
counts/lengths, fallible part allocation, and checks cancellation before
publication. Existing backend staging transactions and File private
generation publication remain unchanged; this is not an apply executor.

| Command | Result |
|---|---|
| `cargo test --locked --offline -p ibcmd-restructure --lib configuration_service::` | 7 passed, 0 failed |
| `cargo test --locked --offline -p ibcmd-rs --test integration file_infobase::ordinary_cf_load_ --no-default-features -- --test-threads=2` | 4 passed, 0 failed |
| Previously built integration harness `file_infobase:: --test-threads=2` | 26 passed, 0 failed (includes the four new tests) |
| Same integration harness `cf_config_save:: --test-threads=2` | 5 passed, 0 failed |
| `cargo test --locked --offline -p ibcmd-rs --lib mssql::cf_load_stage::tests:: --no-default-features` | 6 passed, 0 failed |
| `cargo test --locked --offline -p ibcmd-rs --lib postgres_infobase::tests:: --no-default-features` | 4 passed, 0 failed |
| `cargo test --locked --offline -p ibcmd-rs --lib file_infobase::tests::long_rows --no-default-features` | 1 passed, 0 failed |
| `cargo clippy --locked --offline -p ibcmd-restructure --no-deps --lib -- -D warnings` | pass |
| `cargo fmt --all --check` | pass |
| `git diff --cached --check` | pass |
| `tools/validate-physical-adapter-policy.ps1 -RepositoryRoot .` | pass, unchanged baseline |
| `npx --offline --yes @fission-ai/openspec@1.6.0 validate replace-native-configuration-operations --strict --no-interactive` | pass |

The File CLI test creates separate ordinary empty bases with the built-in
tool for both 8.3.27.2214 and 8.5.1.1529, loads retained native archives
(`config_compat/c10_e27/input.cf` and `tiny.cf`), exports, saves an own CF,
and repeats load/export to another empty base. All non-versions packed rows
and the complete physical inventory match. The output metadata trees match
the candidate direct CF export byte-for-byte, excluding ConfigDumpInfo.xml
(its service-version counter is checked separately). Native fixture bytes
stay unchanged. The synthetic two-pair-deficit archive assigns zero only to
the trailing serialized entries; strict database parsing rejects its original
counter. Unknown count, missing body, case collision, non-main marker, wrong
root owner, unknown version and late truncated/trailing compressed payload
controls leave the existing File image, its prior backup and source unchanged.
The valid high-ratio case stages the exact packed body, readback decompresses
to the authored bytes, and the script-only research path stays bounded.

Read-only archive admission also passes retained native Format15/Format16
8.3.27 controls, `tiny.cf` and the existing synthetic Full Matrix archive
(4.36 MB). No Full Matrix database or XML tree was materialized. The SQL
tests use the synthetic MSSQL bulk file and local PG wire COPY/INSERT tests;
they decode actual delivered version-map bytes, confirm exact row/part
inventories and preserve non-service payloads. Required script-only archive
extraction/regression suites still pass.

No live SQL staging, native process or new native measurement was performed.
The live PostgreSQL/MSSQL and full apply acceptance matrix remains open;
these tests do not prove a complete create/load/apply/export cycle.
In particular the historical native HelpSearch evidence requires subsequent
apply/index publication to omit an asset with a nil version assigned by the
two-tail archive conversion. This load increment retains the asset's payload
and the measured nil version but does not modify the apply planner or caches.

## Integration review follow-up

An additional actual File CLI control mutates only the valid `version` row's
compatibility, leaving the root and configuration descriptor intact. On the
first integration run the mismatched archive was incorrectly staged (exit 0).
The ordinary shared load now binds the version compatibility to the validated
configuration descriptor before conversion or publication. Repeating
`cargo test --locked --offline -p ibcmd-rs --test integration file_infobase::ordinary_cf_load --no-default-features`
passed all four cases, including refusal preserving the complete database and
backup bytes, high-compression Source, and both-profile retained archives.
The exclusive test temporary directory was checked after each run; no test
database or archive was retained.
