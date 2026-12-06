# Ordinary CF load review correction — #877, 2026-12-06

Review base `631062d146ca8e813f2a45d82aba539918bea573`. Failing-first commit
`4a7fc38ac0fe36c50fda748ff699c22800a7ece2`; first corrected transport
`814aff4924d18de2df1929f9ca5a809b1fabf746`; complete ordinary target
admission correction `033b83af64b0db30a9c452d3e776aa67268e13f4`
(tree `dc1990eb934b86df99a9c9ae407ebfa8dd4856e9`).
No platform executable, live SQL connection, named application database,
application credentials, or license/instance data was used.

## Observed reds

- The actual File CLI test on a retained tiny fixture loaded a CF containing
  the matched unfinished `commit` row instead of refusing it. The fixture
  already held a prepared stage and backup. The regression keeps those exact
  preimages on refusal.
- The File final-publication callback test returned success rather than the
  injected typed cancellation at the private-candidate gate; it now verifies
  that both the existing image and backup remain byte-identical.
- The binary PostgreSQL protocol test produced one row yet accepted a
  `COPY 0` receipt; missing, wrong, and repeated completions are now refused.
- On transport commit `814aff492`, both new nonordinary-relation tests
  failed explicitly with `NonordinaryRelation unexpectedly published`.
  The follow-up checks ordinary relation identity before name-based locks
  and physical reads, and before publication, on both SQL backends.

## Scope and verification

- Normal CF intake rejects case aliases of the canonical archived removal
  marker, unfinished names, new-suffix rows and dynamic operation markers
  and aliases before conversion. A matched versions pair does not admit
  these operation rows. The exact canonical archived marker is discarded,
  and a destination-specific list built. All normal archive coverage and
  byte-preservation controls remain.
- All three normal loaders validate the complete ordinary active physical
  roster, including native counted-prefix entries and mandatory root,
  version and owner rows, rather than converting unclassified active names
  into planned removals. Reject unresolved dynamic Params and unsettled
  SchemaStorage; do not synthesize service state. File uses the held full
  descriptor fingerprint and verified private candidate, with both
  publication callbacks and a typed final cancellation.
- PostgreSQL pre-admits the six ordinary local relation OIDs before lock,
  matches them against the held transaction and precommit observation,
  checks the measured ConfigSave shape, exact DELETE and binary COPY or
  parameterized INSERT receipts, and actual ConfigSave headers, timestamps,
  parts and bytes, including `deleted`. The complete retained six-table
  preimage is compared before actual COMMIT.
- MSSQL no longer reads its normal CF source through a pool before ordinary
  admission. A dedicated read-only transaction checks visible ordinary core
  relation definitions, captures exact IDs before locking, rechecks after
  locking, then reads the held source. The subsequent writing transaction
  rebinds those IDs and complete physical preimage, including the source used
  for `deleted`. The local temporary stage is private to the dedicated TDS
  session; typed row inserts require exact receipts. The held layout,
  actual postimage and final state/cancellation checks precede explicit
  COMMIT; an unconfirmed commit is not reported as a rollback.
- The bounded research `mssql-load-config --script-only` renderer and the
  existing XML staging route retain their separate contracts. No new
  dependency, policy allowance or schema decoder was added.

| Command (locked, offline where supported) | Result |
| --- | --- |
| `cargo test -p ibcmd-rs --lib cf_load --no-default-features` | 11 passed |
| `cargo test -p ibcmd-rs --lib postgres_infobase:: --no-default-features` | 7 passed, including existing XML controls |
| `cargo test -p ibcmd-rs --test integration file_infobase::ordinary_cf_load --no-default-features` | 5 passed, retained native/own roundtrip on 8.3.27 and 8.5.1, high-compression, marker/backup controls |
| `cargo test -p ibcmd-rs --test integration cf_config_save:: --no-default-features` | 5 passed |
| `cargo test -p ibcmd-postgres -p ibcmd-sql -p ibcmd-config-apply --lib` | 20 + 46 + 237 passed; includes native counted-prefix active roster and context admissions |
| `cargo test -p ibcmd-config-apply --test config_reset_protocol --test postgres_snapshot_protocol` | 2 + 21 passed |
| `cargo clippy -p ibcmd-postgres -p ibcmd-sql -p ibcmd-config-apply -p ibcmd-restructure --all-targets -- -D warnings` | passed |
| `cargo fmt --all --check`, `git diff --check` | passed |
| Physical-adapter policy with original baseline; self-tests | passed |
| `npx --offline --yes @fission-ai/openspec@1.6.0 validate replace-native-configuration-operations --strict --no-interactive` | passed |

The root library's pre-existing compile-warning inventory was unchanged
(13 warnings), the integration harness's 49 warnings unchanged. No new
allowance masks them. Root test filters overlap and counts are not additive.

The PostgreSQL protocol harness checks real client framing and states against
a synthetic loopback server, including nonordinary catalog input,
changed OIDs, short COPY/deletion/INSERT receipts, changed generated removal
marker and retained bytes, terminal ROLLBACK instead of COMMIT, and late typed
cancellation for both TEMP and no-TEMP routes. The MSSQL test is a synthetic
dedicated-session interface, not a successful TDS server execution: it
checks the ordinary catalog-before-lock/after-lock ordering, source and
writer identity binding, local stage parameter values, retained preimage and
postimage, cancellation and refusal controls. Real PostgreSQL/MSSQL matrix
and final integrated merge gate are not claimed here. File proof uses
actual small disposable .1CD images and no native tools.

## Resource custody

Owned worktree `F:/ibcmd-877-cf-load-review-fix`; owned target
`F:/ibcmd-877-cf-load-review-fix-target`. These were absent at allocation,
distinct from other workers; initial free F space approximately 252.3 GB,
25 GiB reserve maintained. No live database, SQL temporary resource or
persistent user data was created outside the synthetic sessions. The only
extra checkout fixture was the exact 1,332-byte pinned rights fixture from
the existing immutable submodule pin, verified against its Git blob;
no full fixture clone.

Test scratch images, backups, archives and research rows/scripts are
Drop-owned. The red temp roots were emptied and removed after those runs;
the retained green build cache was used by each immediate next targeted
cycle. A guarded shell removal of the empty green temp parent was blocked
by policy; that exact small parent was retained while the imminent build
used it. Pre-existing OpenSpec tool cache was reused; the two per-run npm
logs and node compile-cache in the owned target were accounted for separately.
Policy self-tests removed their own random scratch trees. After the final
test, the only remaining disposable temp files were those tooling logs/cache
(574 files, 1,475,580 bytes) under the owned target, with no detached fixture.
Before final cleanup: target resolved exactly, 13,058 files, 6,585,301,992
bytes, zero reparse points, no active owned build/test process. Standard
`cargo clean --target-dir` removed all 13,058 files (6.1 GiB). Both target
and temp directory were verified absent. F free bytes before/after cleanup:
245,183,361,024 / 251,392,151,552 (concurrent workers may also affect free
space). C and E were not used for test outputs. Preserve only this compact
receipt and the committed implementation/tests; the owned worktree is
removed after the evidence commit and absence checked in handoff.
