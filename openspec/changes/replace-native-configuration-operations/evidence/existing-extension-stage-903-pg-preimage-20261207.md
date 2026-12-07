# Ordinary PostgreSQL stage preimage (#903)

The ordinary existing PostgreSQL bundle and named CFE stage now use the
same held complete registry admission as settled named apply (#909). Every
selected and unselected peer must bind its physical registry epoch, decoded
envelope, active CAS root digest and stored root Version before any source
overlay is published. This is a correction to the existing refusal contract,
not a new registry format or a new lifecycle publisher. The full physical CAS
census is checked within the same held transaction. No additional metadata
relation is written and unchanged source still creates no stage rows.

## Regression and verification

The full-route regression uses the existing clean-room CFE descriptor and
ordinary loopback PostgreSQL fixture. Its named input is independently packed
from the complete fixture; its bundle input is the existing complete per-
dialect expected source tree, with a real root Version edit on the negative
bundle controls. No real registry or CAS row is fabricated or inserted.

```text
cargo test --locked -p ibcmd-rs --lib postgres_bundle_and_named_stage_require_complete_registry_preimage --no-default-features -- --nocapture
```

RED on master `16b1fdeeb`: the actual CLI `config load --extension=E`
returned exit 0 for an invalid unselected peer epoch, failing with
`accepted stale 8.3.27.2214 named=true BadEpoch`. Two initial harness setup
attempts first corrected an unsupported `--report` option and the mock's
missing exact retained `count(*)::bigint` response; neither is counted as the
regression.

```text
cargo test --locked -p ibcmd-rs --lib --no-default-features -- dropin::extension_save::sql::tests:: dropin::extension_bundle_import::postgres::tests:: dropin::extension_update::sql::tests:: --test-threads=1
```

GREEN: **17/17** tests, no failures or ignores. Within the new full CLI
regression, 20 coordinates passed:

| Profile | Route | Exact source no-op | Invalid selected/peer epoch/Version |
| --- | --- | ---: | ---: |
| 8.3.27.2214 | Named CFE | 1 | 4 |
| 8.3.27.2214 | Complete bundle | 1 | 4 |
| 8.5.1.1529 | Named CFE | 1 | 4 |
| 8.5.1.1529 | Complete bundle | 1 | 4 |

The four no-op controls complete the held transaction with COMMIT and no
DML. The sixteen negative controls require the physical registry query,
ROLLBACK, and no retained postimage read or DML. The wire peer refuses
unexpected protocol messages; thus an attempted extended-protocol INSERT
cannot masquerade as success. Adjacent existing publication owner, active
graph, settled #909 no-op and exact property receipt tests still pass.

`cargo xtask affected` identified the root suites and integrated CI. The
integrated candidate's independent review and mandatory CI are the merge
gates; no test was disabled and no dependency was added.

## Remaining lifecycle evidence

No new independent genuine PostgreSQL existing-extension capture was found.
The historical 2026-12-05 own PostgreSQL bundle harness (`2f11695a1` and its
evidence) explicitly used synthetic registry/CAS seeding; it is not an
ordinary registration or a PostgreSQL content-publication witness. Retained
File/MSSQL content captures and the separate property-update replay establish
neither the PostgreSQL final-marker lifecycle nor an ordinary prepared
content transition. The matching-source stage writer already produces an
empty plan for a no-op, and intentionally refuses pre-existing preparation;
it cannot legitimately generate a same-content prepared cleanup fixture.
The prepared PostgreSQL apply route remains explicitly refused. Full #903
and #909 acceptance still needs genuine local ordinary-extension before,
staged and applied states on each exact build, including independent
registry epoch/Version, retained service/schema and final-marker evidence;
actual isolated stage/apply/export/repeat cannot be asserted from loopback.

## Cleanup

The private per-run temporary directory was checked empty and removed after
formatting, each of the three RED attempts (two harness corrections, one
actual regression), GREEN and `affected`; each deletion was verified.
No database, backup, native tool data or source output remained. The sole
dedicated build target was kept only for the immediately following runs.
All 2,511 files (1,533,438,613 bytes) were removed via `cargo clean
--target-dir` after checking no process or reparse point used it, then its
absence was verified. Sampled F-disk free bytes: 260,788,940,800 before the
cold build, 258,493,607,936 after the first harness attempt,
258,141,069,312 after actual RED, 257,372,315,648 after GREEN,
257,430,740,992 before target cleanup and 258,874,392,576 after it.
Other agents ran in parallel. Only the compact source/evidence changes are
retained in Git.
