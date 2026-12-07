# Live MSSQL selected ordinary scalar template bodies (#913)

Exact clean candidate `e97b4d6c188093abe0405a2c284872bf18d74a90`, tree
`0af2b7a4de4420449b7c87a84e40a9e41c3f9357`, built with
`cargo build --locked -p ibcmd-rs --bin ibcmd-rs --no-default-features`.
Own candidate SHA-256
`6647d48650fa89e9d30597a1c9e82ea11b94ea5f4606708cd64dc169494aadbd`.
Both live cells use explicitly isolated local SQL Server databases and the
same tiny clean-room family recipe as the prior File/PostgreSQL evidence.
Candidate `PATH` is empty, settings isolated. No platform executable or
native XML/CF operation, licence or authorization change is used.

## Red first, then exact live matrix

On the untouched parent `a424dc01632aa05d74ae6fe41c26308542562c04`
(binary SHA-256 `5ebb2e354177f531f9ae4f84f8f50ace467282828d5c8888675f4c6408ea8ef9`),
the actual public `infobase config import files --partial --base-dir=...`
on 8.5.1.1529 returned success but emitted only the three body rows and
`root`, `version`, `versions`. The regression failed at the exact nine-row
receipt (line 600 of the harness): the three retained owner descriptors
were absent. Wrong-owner refusal and the preceding whole import/CF own
publication passed. No selected apply was attempted on this red run.

The candidate dispatches only the existing scalar CommonTemplate body-only
cohort to the shared typed selected owner/body/versions planner. The same
complete ordinary six-relation SQL Server preimage/postimage transaction
owner as CF staging is reused. It admits exact selected physical roles,
guards occupied stage and unresolved generation/schema state, rebinds
catalog identities and every retained row under the publishing locks,
checks complete exact stage rows, and revalidates held source custody
before the upload and after the precommit observation. Per-part cancellation
is cheap; the whole source census is not recomputed on each upload part.
Other selected families and the existing generic apply admission are
unchanged.

| Exact platform profile | Own initial XML → apply → CF/new DB | Selected text, BinaryData, zero body | Reset, apply and repeat |
| --- | --- | --- | --- |
| 8.3.27.2214 | PASS, exact 15 source files | PASS, exact nine physical stage rows; only three body paths change | PASS |
| 8.5.1.1529 | PASS, exact 15 source files | PASS, exact nine physical stage rows; only three body paths change | PASS |

Both cells create independent own initial and CF-reload disposable DBs;
initial Config/ConfigSave/Params counts are 17/0/23. The only direct SQL
write after own initial creation is one ordinary synthetic application
Document row used to check data preservation. All source stage/reset/
apply/save/export writes are performed by the own CLI.

The selected sparse source changes text (UTF-8 BOM and CRLF), a nonempty
binary to zero bytes, and a zero-byte binary to nonempty bytes. One source
owner's unselected comment also differs on purpose. An incorrect owner
UUID refuses without changing the database. The actual nine-row receipt
contains exactly each of the three original owners, each selected `.0`
body, and `root`, `version`, `versions`. The packed owner, root and version
bytes, attributes and lengths equal the retained active rows. Active and
protected service/application/schema state remains unchanged by stage.
The occupied-stage repeated import refuses, preserving the entire prepared
preimage. Effective XML differs from initial XML only at the three body
paths, with payload hashes equal to the authored bytes (ignoring only the
generated ConfigDumpInfo). Reset restores the exact active preimage and
generation before re-staging. Both actual `config apply --dynamic=disable`
calls publish the stage, leave ConfigSave empty, and retain all unrelated
source files and application Document data, Params, Files excluding the
independently checked ordinary MobileVersions transition, DBSchema,
SchemaStorage and column/index census. A second empty-stage apply preserves
that complete resulting state. Thus the existing measured generic 27 and
portable 1529 apply routes suffice; no widened generic route was needed.

## Automated checks and receipt recipe

- `cargo test --locked -p ibcmd-rs --lib --no-default-features mssql::cf_load_stage::` — 10/10, including the exact synthetic late whole-postimage custody refusal (rollback) and planner refusal (no upload). Existing CF guards remain covered.
- `cargo test --locked -p ibcmd-rs --lib --no-default-features sql_server_scalar_dispatch_is_only_the_common_template_body_role` — 1/1.
- `cargo fmt --all -- --check`, physical-adapter policy (unchanged baseline), `git diff --check`, and strict OpenSpec validation — all passed.
- `cargo xtask affected` identified the root coverage and all earlier integrated changed crates. The full combined CI gate and independent review remain the integrator's separate acceptance step; this run did not duplicate that gate.

The local baseline multi-backend harness SHA-256 is
`b3074af440af22bb1487db9fe864fa39a4198c04e1135588c1ca2273272623b2`.
Its own scratch copy for these receipts, SHA-256
`c8f33064c996b690b8fc6d350e1b066a0b7fb6c03f433cbf17bdfe75765e42a1`,
uses the same selected-template branch with MSSQL independent ordered JSON
SHA-256 receipt queries, exact nine-name schedule, owner bytes comparison,
wrong UUID and unselected comment cases, reduced initial body bytes, and
the existing disposable lifecycle/cleanup. No original shared harness was
modified. The two valid runs use `-Profile 27` or `85`, `-Backend MSSQL`,
`-SelectedTemplates`, `-CandidateBinary <exact candidate>`. Both processes
exit 0. The earlier same 85 command on the parent exits 1 for the exact
row-count/key-set RED above.

## Cleanup receipts

Each cycle proves its owned names absent before creation and verifies normal
DROP after zero active sessions; both databases, all four physical SQL
files, and the uniquely owned corresponding scratch directory are absent
after every run, including RED. Bytes and free space are measured, C/D/E/F
order; other actors run concurrently. The uncreated additional XML DB name
is not counted.

| Cycle | Scratch suffix | Scratch bytes | DB / CF DB bytes | Free before C/D/E/F | Free after C/D/E/F |
| --- | --- | ---: | --- | --- | --- |
| 85 RED | `0fb6a38367a8` | 132635246 | 16777216 / 16777216 | 24680079360 / 33262780416 / 270728916992 / 251136925696 | 24639201280 / 33262780416 / 270728732672 / 251136925696 |
| 85 GREEN | `963825ce8df8` | 132732782 | 16777216 / 16777216 | 24677085184 / 33262780416 / 270727471104 / 250978385920 | 24681799680 / 33262780416 / 270727397376 / 250730897408 |
| 27 GREEN | `a971ba848044` | 132722224 | 16777216 / 16777216 | 24626163712 / 33262780416 / 270727352320 / 250669273088 | 24651882496 / 33262780416 / 270727258112 / 250591924224 |

The unit scratch census is zero after every completed test command. The
owned build target is retained only for the next planned check then cleaned;
the separate temporary OpenSpec cache removal attempt was policy-blocked
(63,685,230 B in the same owned target), with ample reserve, not retried.

This evidence completes the **bounded ordinary existing scalar body** live
matrix alongside the prior File and PostgreSQL results. It does not claim
arbitrary templates, descriptor additions/deletions, mixed unmeasured asset
roles, or generic/dynamic/structural apply across all configurations.
