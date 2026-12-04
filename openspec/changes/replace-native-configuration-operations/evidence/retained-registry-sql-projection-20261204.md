# Retained registry-only descriptor SQL publication (2026-12-04)

## Complete immutable product replay

The preceding File checkpoint was rebuilt from the clean commit
`88b4422b92b399f5aa0a552aa3da8275de84088f` with `cargo build --locked --profile iter`.
The embedded build identity reported this full commit and `dirty=false`;
binary SHA-256:
`73f2afdf74b11258387b1b8daa96662898b84827a96174e11aceaa01702449d6`.
The committed `tools/replay-existing-registry-leaves.py` was executed
against the frozen native preimages with the exact binary and reader
digests. Immutable receipt SHA-256:
`2609fe74836a288bc92c358daaf52654b3ecdb2a607160a11d91ceb3fa77b62f`.
It reproduced all 19 successful imports, 15 strict full File lifecycle
passes, and four explicit safe refusals (SessionParameter.Type and
DocumentNumerator.NumberLength on both profiles). The harness returned
nonzero as required for an incomplete matrix. The original four-MB
native controls were unchanged; no native platform command was called.
The same clean checkpoint passed all 36 `cargo xtask check --keep-going`
steps and the seven required GitHub checks (three expected skips).

## SQL Server adapter

An actual generated StyleItem source graph and SQL timestamp/census
representation supplied the new test-first witness. With the retained
SQL route absent, `retained_sql_descriptor_edit_binds_actual_registry_and_both_physical_censuses`
failed at `retained root leaf SQL scope must be admitted` (0/1). The new
adapter uses a cheap root membership/digest hint only to select a possible
ordinary transition; admission recomputes the common checker and complete
registry projection against all active/staged bytes. It binds every
staged and replaced physical row, including multipart census, sizes,
attributes, payload hashes and equivalent SQL clock representations.
It rejects application registration work, nonempty extension schema or
unclassified schema roles. The six extension-state tables and absence
of application registration tables are checked at planning and under
transaction locks. The complete Config/ConfigSave/Params/Files/DBSchema/
SchemaStorage preimage is checked again before the transaction mutates
any configuration row. The later selected registry reader must still
match the full proof. The typed registry postimage, not a second synonym
guess, joins the existing logical service epoch and postimage checks.

The admitted 8.3.27.2214 exclusive route uses its existing SQL apply
capability. The 8.5.1.1529 exact-build route has the independent
`mssql.config.apply.existing-registry-leaf` capability hook; at this
historical checkpoint it was **not declared supported**. New native SQL
same-stage comparison was then the planned acceptance. The later own-only
source-I/O contract is specified separately in
`enable-existing-registry-leaf-851529`; it requires actual guarded 1529 own
SQL lifecycle evidence together with frozen independent references, and
does not claim a new native SQL comparison. The File result alone is still
not sufficient to change this profile declaration. Other released profile
routes are unchanged.

## Shared PostgreSQL planning

The existing locked PostgreSQL context now also accounts for orphan
extension restructuring state and unknown extension schema roles when
constructing its complete structural facts. The retained StyleItem value
and synonym edit is checked over the same source graph using PostgreSQL
physical clocks. It plans an exact registry replacement without schema
or application table operations, consumes the stage, and refuses both
missing and busy extension facts. This is a real common-planner test,
not a claim of live PostgreSQL publication.

## Verification

- `cargo test --locked -p ibcmd-config-apply --lib mssql_config_apply::existing_registry_leaf::tests`:
  three passed (both profiles in each), including digest/clock/unknown-schema
  refusal and exact typed registry epoch composition.
- `cargo test --locked -p ibcmd-config-apply`: 396 passed, 0 failed,
  47 pre-existing explicitly opt-in live/lab tests ignored.
- `cargo test --locked -p ibcmd-mssql-live`: 159 passed, 0 failed,
  one explicit live test ignored; the 1529 profile test checks that the
  File-only evidence does not declare the new SQL capability.
- `cargo clippy --locked -p ibcmd-config-apply -p ibcmd-mssql-live --all-targets -- -D warnings` passed.
- OpenSpec strict validation, physical-adapter policy guard and its self-tests passed.
  The new SQL module was scanned independently: zero guarded occurrences.
  Its required new baseline file entry is empty; all 462 previously
  recorded baseline entries were compared and are exactly unchanged.

Live SQL and new native same-stage references remain unmeasured. The local
SQL Server default data directory is outside the designated F volume;
the established owned SQL lab mechanism must explicitly keep its new
physical files on F. The PostgreSQL lab cluster is on F. Neither was
modified during the planning verification.

The native File plan now accepts explicit repeated `--case`/`--profile`
selections and records the exact case census without changing the reserve.
The selected four unresolved parameter/numerator cases validated in
read-only mode, requiring 2,332,523,616 bytes peak above the 15 GiB reserve.
The full 53-case plan still validated and requires 4,385,916,773 bytes.
Available space at that check was 16,158,900,224 bytes: neither execution
was eligible. The SQL lane retains its 20 GiB reserve.
