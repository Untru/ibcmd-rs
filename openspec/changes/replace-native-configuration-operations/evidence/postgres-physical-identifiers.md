# Exact PostgreSQL physical identifiers

## Failure and correction

An independently reproduced regression used two synthetic tables with names
that differed only by case and different integer rows. The upper-case table
held an uncommitted UPDATE. The previous executor folded both catalog names
to lower case, locked/read the lower-case table twice, and successfully
published configuration while the other writer remained active. Its
recovery artifact consequently recorded identical row digests for two
different physical tables.

The regression test first failed because apply returned `executed=true`
despite the conflicting writer. The unit test also failed with nine lock
identifiers where ten distinct exact names were required.

`LockedSnapshot` now preserves exact physical identifiers in its lock set
and `require_locked` lookup. The physical adapter quotes the entire raw
identifier, doubling embedded quotes without folding or splitting it.
Typed native DDL names are explicitly converted to their renderer-defined
storage spelling only where a typed plan becomes a physical operation.
Case aliases are supported; they are not rejected as a class.

Both apply and recovery use `begin_with_full_inventory`, which checks the
complete catalog inventory under the initial locks before configuration
preimage reads. A relation introduced after discovery causes a refusal.
Recovery also rechecks inventory before interpreting or publishing rows.

## Reproducible checks

The opt-in `postgres_case_alias_live` test uses disposable, own-created
clones and an empty candidate PATH. It checks both supported profiles:

- A writer on the exact upper-case table prevents CLI and library apply.
- Lock membership preserves both names and refuses an unadmitted spelling.
- A mixed-case identifier containing an embedded quote and a dot is quoted
  and preserved correctly.
- Recovery manifests retain distinct names, row counts and row digests.
- Apply, repeat and recovery preserve all synthetic rows.
- A writer on the upper-case table also prevents recovery.
- Committed drift in that table refuses recovery without altering other data.
- Exact restoration succeeds once the recorded postimage is restored.
- A stale complete inventory is refused before configuration snapshot reads.

The earlier snapshot live test now submits its actual lower-case physical
name explicitly and verifies that the upper-case spelling is not admitted
implicitly. The four original first-publication cases and their failure/
recovery checks continue to run without case aliases.

No native oracle, external dependency or schema/vendor change is introduced.
The physical policy baseline is unchanged. Overall #817 acceptance remains
open for subsequent configuration changes and full application verification.

## Results

- Updated exact-case unit: red with `9 != 10`, then green.
- Real upper-case writer case: red with `executed=true`, then green on
  both supported profiles with the matching rebuilt CLI and library.
- Four original first-publication live cases: passed, including real apply
  and recovery SQL failures, rollback, drift/corrupt-pack refusals and exact
  restoration; created-table counts remain zero, zero, three and three.
- Existing snapshot live cases: both passed, including all sixteen physical
  drift cases, lock ordering, cancellation, panic rollback and Unicode bounds.
- `cargo test --locked -p ibcmd-config-apply`: 235 passed, zero failed.
- `cargo clippy --locked -p ibcmd-config-apply --all-targets -- -D warnings`:
  passed.
- `tools/validate-physical-adapter-policy.ps1`: passed; no baseline change.
- Root binary build with `--locked --no-default-features`: passed.

All eight final live runs used empty candidate PATH. The private immutable
manifest records the matching binary, source, artifact and log digests.
Only newly owned disposable clones were used for the regression; the
independent review's databases were not modified.
