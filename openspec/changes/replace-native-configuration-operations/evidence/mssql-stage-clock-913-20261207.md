# Held SQL Server ordinary stage clock (#913)

2026-12-07 local date (SQL receipts use UTC). Exact corrected code
`e1d31e2a2ccca96d2251ac3ba008151ac49fd880`, tree
`e8df45eb00e0c737f97dd7dd3803214845e5e48f`; built clean with
`cargo build --locked -p ibcmd-rs --bin ibcmd-rs --no-default-features`,
SHA-256 `642e54b96bd99ea659a9fb69a85ab1305dbe93116aac6b43a964877acaf2a1ef`.
This addresses the independent review's clock defect in the earlier
[selected scalar live proof](live-mssql-selected-templates-913-20261206.md).

## Red and fix

The exact earlier `e97b4d6c188093abe0405a2c284872bf18d74a90` candidate
(SHA-256 `6647d48650fa89e9d30597a1c9e82ea11b94ea5f4606708cd64dc169494aadbd`)
reproduced a wrong clock in a real disposable 8.5.1.1529 SQL Server DB
created by the own public `infobase create --date-offset=0` command. All
nine valid selected rows were stamped outside the independently read SQL
UTC interval `2026-12-06T21:00:54..2026-12-06T21:00:54` because the stage
transport hardcoded `+2000`. The test failed at the actual stage timestamp
receipt (line 600 of the offset-aware harness). The preceding own initial
XML/CF publication succeeded. No selected apply was executed on RED.

The same ordinary CF/selected-stage transaction owner now admits and binds
the exact physical `_YearOffset` identity in addition to the six core
relations. Its ordinary visible native layout (`Offset int not null`)
and singleton are checked under the dedicated read transaction. The
writer rebinds the full represented relation identities and held physical
row sets, obtains the `_YearOffset` table lock, verifies the expected
singleton value, rechecks the catalog, and derives a typed UTC SQL Server
datetime2 clock before deleting/inserting any durable row. SQL Server's
own `DATEADD` verifies representability; no new arbitrary numeric limit
or default-value guess is imposed. A session-local single timestamp
receipt is independently read in the held precommit observer, which again
checks the exact offset and core identities and binds every stage time to
that receipt. All existing exact ConfigSave row and held source custody
guards remain in place. No auth, masking or other server setting is changed.

## Live matrix on the corrected exact candidate

| Exact profile | Own created `_YearOffset` | Independently observed UTC publication clock interval | Full selected lifecycle | CF-reload |
| --- | ---: | --- | --- | --- |
| 8.5.1.1529 | 0 | 2026-12-06T21:05:20..2026-12-06T21:05:22 | PASS | PASS |
| 8.3.27.2214 | 2000 | 4026-12-06T21:08:22..4026-12-06T21:08:24 | PASS | PASS |
| 8.5.1.1529 | 2000 | 4026-12-06T21:08:16..4026-12-06T21:08:20 | PASS | PASS |

Every cell repeats the complete previous own-only recipe: separate own
initial XML and CF-reload bases, exact 15 source files, wrong-owner
refusal unchanged, exact nine selected stage rows, unchanged retained
owner/root/version bytes, exactly three changed scalar body files (text,
binary to zero bytes, zero binary to nonempty), occupied-stage refusal
unchanged, reset to the exact active preimage, re-stage, apply, protected
ordinary Document/Params/Files/schema/census with the measured ordinary
MobileVersions behavior, and identical resulting state on repeat. All
three runs exit 0. Every selected staged Creation/Modified time equals
and is within the before/after server clock interval using the **actual**
independently read `_YearOffset` value. No opaque state, application
authorization/licensing operation or native executable was used.

The local offset-aware receipt harness SHA-256 is
`a5f6eb51fd2518b5cddd9bc41499e9c7348b6004e17915e5c3c63c162eecf76e`;
it modifies only a private scratch copy of the earlier harness, adding
`-DateOffset` for both own create calls, selecting the appropriate year
for the synthetic ordinary Document seed, and independently reading the
typed offset/dateadd clock immediately before/after selected import. The
actual receipt requires zero staged rows outside that interval or with
different Creation/Modified. The original shared harness is untouched.

## Automated regression receipts

- `cargo test --locked -p ibcmd-rs --lib --no-default-features mssql::cf_load_stage::` — 11/11, including new `stage_clock_uses_the_held_typed_year_offset_and_requires_the_exact_receipt` (11 coordinates: 0 and 123 admitted; missing, duplicate, null, out-of-int, invalid layout, offset drift before/after write, absent clock and mismatched clock all refuse without durable changes). The simulated write owner also asserts the exact value guard and clock are before durable DELETE, and the independent witness catches a uniform but wrong postimage timestamp.
- `cargo test --locked -p ibcmd-rs --lib --no-default-features sql_server_scalar_dispatch_is_only_the_common_template_body_role` — 1/1.
- `cargo fmt --all -- --check`, physical-adapter guard, strict OpenSpec, and `git diff --check` — passed. No baseline changes, no native run, no newly widened generic apply capability. Combined CI and independent review remain the integrator's gate.

## Per-cycle cleanup

Each cycle owns exactly two newly created uniquely named test DBs (16 MiB
each, four SQL files) and its scratch directory, verifies absence before
creation and removes them immediately after the run. All listed DBs, four
physical files and scratch directories verified absent, including RED.
The two default reruns are independently owned concurrent cycles; free
bytes reflect other concurrent agents and that other cycle (C/D/E/F order).

| Cycle | Scratch suffix | Scratch bytes | DB / CF DB bytes | Free before C/D/E/F | Free after C/D/E/F |
| --- | --- | ---: | --- | --- | --- |
| 85 offset 0 RED | `67389f95856a` | 132661760 | 16777216 / 16777216 | 24677056512 / 33262780416 / 270726672384 / 250501730304 | 24677175296 / 33262780416 / 270726672384 / 250501615616 |
| 85 offset 0 GREEN | `3ac50a214b21` | 132743016 | 16777216 / 16777216 | 24688590848 / 33262780416 / 270725971968 / 250489208832 | 24653996032 / 33262780416 / 270725943296 / 250156806144 |
| 27 offset 2000 GREEN | `b23ddc7be4b7` | 132732446 | 16777216 / 16777216 | 24689438720 / 33262780416 / 270725935104 / 249864511488 | 24658202624 / 33262780416 / 270725935104 / 250313744384 |
| 85 offset 2000 GREEN | `194feddee101` | 132743004 | 16777216 / 16777216 | 24689516544 / 33262780416 / 270725935104 / 250237796352 | 24676749312 / 33246003200 / 270725935104 / 250158141440 |

Unit scratch census remains zero. These receipts strengthen the existing
bounded ordinary scalar profile/backend matrix; they do not establish
runtime parity or arbitrary template/structural/dynamic apply support.
