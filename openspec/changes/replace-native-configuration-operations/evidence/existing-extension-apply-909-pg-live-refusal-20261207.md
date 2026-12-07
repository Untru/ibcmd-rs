# Live PostgreSQL complete-registry refusal — #909, #903

2026-12-07. Executable built from accepted production source
`b3e568e3177cc60f29ab0ce2767273bea47c9b96`, tree
`f1341697aff985b8590f6a3c62758d2b1171979a`, SHA-256
`133cd26cd8bc6572fbe89a4786deec900bcaac4c7a21031d4ab1e7d38814a406`.
The then-current master `a91955a36383cdea03cd1a7a711b126bde68d265`
differs from that built tree only in the two release-audit/test files.

The independent #890 native synthetic list/control witness index
`sql-replay-c98cff074f/run-index.json` retained SHA-256
`dae62000f0dcf34a94ea5c2e9e45fde85c2f5a2ad1da3b27127e89ed97967f97`.
Per-profile original registry and raw full SQL snapshots matched their
manifest step hashes, and the trimmed original snapshot matched its
separate snapshot hash (no line-ending normalization before hashing).

| Exact profile | Witness manifest SHA-256 | Witness snapshot SHA-256 |
| --- | --- | --- |
| 8.3.27.2214 | `856a266686b181f09c93b9df5a14bca91363b3fe3881e90ddddd90f6d4f9f16a` | `a708b247640a818c96b481e2b6e9f2299b6f9137a19bf547cde75cdcf5f33f0b` |
| 8.5.1.1529 | `37a862367b65d1facb1f3be85cb7b32f90788ea0c798c7cef737d67b519e43b2` | `af3efcfcc684089ee89214f337b0adcff8ae1d24e54ae3a59922136a3d3f6e03` |

Each unique fresh disposable PostgreSQL 18.1 database was initialized
through `ibcmd-rs infobase create --create-database --locale=ru_RU`, explicit
exact profile and direct SQL connection, isolated settings and empty PATH.
The three extension relations were initially empty. To construct only the
historical synthetic **existing-state negative-test fixture**, the independent
fixture harness reproduced all three immutable registry records and all nine
CAS rows without altering any fields, excluding any peer or generating any
record. Independent exact canonical row comparison confirmed the complete
fixture. No production first installation is simulated. No security, tenant,
licensing, authentication, host or server settings were changed. No native
source or platform command was invoked.

The sealed cohort includes an experimental distributed peer. The complete
cohort is deliberately outside the ordinary apply contract even when the
requested name itself is ordinary. Two existing ordinary names and a repeat
of the first were passed through `infobase config apply --extension=<name>`
with an explicit report.

| Profile | Actual refusals | Independent full layout/all-row snapshot before and after (same SHA-256 each time) | Registry / CAS / prepared rows |
| --- | ---: | --- | --- |
| 8.3.27.2214 | 3/3 | `e2e5e2b2c07d0eb00a0b6b754c3e897fc9891d86a8ff4dc072c725601fb743fd` | 3 / 9 / 0 |
| 8.5.1.1529 | 3/3 | `09eb215e2a1ad6b8f93a0be6197f8c6337d71bf0c2bfab14553d4f3f4921a532` | 3 / 9 / 0 |

All six exit statuses were -1, report `ok=false`, with
`extension inventory: selected extension has no classified local active CAS image`.
All six report SHA-256 values matched
`1d2b3e01532c17a1a8e2fa4ad68c7eceadd74fcc5876c9919dc4da8107f60307`.
The independent snapshot was obtained with a repeatable-read read-only SQL
transaction, including relation identity, all column/index metadata and
the complete ordered row set of every ordinary relation. After the repeat,
both fixture tables independently matched the complete original rows and
there was no preparation. No write was inferred from a CLI exit status.

An initial harness attempt detected a line-ending mismatch before any
resource creation. The next 27 cycle reached the correctly closed
preconnection refusal because of an inherited empty research-override
environment value. The harness then removed this variable entirely before
the final runs. No product guard was changed, and both completed cases
reached the intended whole-registry refusal.

## Cleanup

Every case created one uniquely named disposable database and a separate
temporary file root, both identity-checked and absent before creation.
Normal database drop required verified same server/database OID and zero
connections, and catalog and physical database directory absence was
checked. Only owned scratch was removed. No retained native evidence or
other run resource was changed. The environment's existing PostgreSQL data
storage was on E; file scratch was on F. The one precreation failure
created neither resource. The two completed cases and the earlier env
refusal were cleaned immediately; all exact targets were checked absent
again after the last case.

| Cycle | DB bytes | Scratch bytes | Free C/D/E/F before → after (bytes) |
| --- | ---: | ---: | --- |
| 27 precreation | 0 | 0 | 28518928384/32663515136/270692564992/256410509312 → 28516753408/32663515136/270692564992/256409751552 |
| 27 inherited env | 10720959 | 123 | 28187901952/32663515136/270692519936/256056745984 → 28206878720/32663515136/270692519936/255921340416 |
| 27 full | 10720959 | 458 | 28254928896/32663515136/270692519936/255688019968 → 28244484096/32663515136/270708772864/255597146112 |
| 85 full | 10720959 | 458 | 28230729728/32663515136/270708772864/255560048640 → 28332675072/32663515136/270708772864/255602708480 |

The compact local harness (13,216 bytes), retained alongside the immutable
receipt, hashes to
`decd45136c792ee6e54fc10804b481656cd2f5cd45f1e8d87c42cd29c4838101`.
No credentials are stored in that harness; no build cache or database was
retained for these cases.

## Boundary unchanged

This is a live negative whole-registry guard proof. It is not a positive
ordinary settled no-op, prepared PostgreSQL content publication, native
parity or a first installer result. Independent complete ordinary local
PostgreSQL before/staged/applied evidence remains required for #903/#909:
selected registry epoch/clock, content-addressed final publication and
marker lifecycle, untouched service/schema state, selected stage consumption
and repeat. Existing File/MSSQL evidence is not substituted.

For #840, the separate first-install evidence still shows distinct 64-byte
opaque initial manifest identity descriptors for all eighteen retained
native creates; initial service lifecycle and registry identity origin
remain unclassified. SQL native creation also changes platform-managed
licensing and other service records; no such state may be inferred or
generated by an ordinary extension writer. All three issues remain open.
