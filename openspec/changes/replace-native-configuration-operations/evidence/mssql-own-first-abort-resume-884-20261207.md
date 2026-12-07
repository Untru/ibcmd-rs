# Own SQL Server first-publication failure and resume (#884)

Base: `16b1fdeebbb026742bbf2de1cb6ca5bfefa877f7`. This is an opt-in
live acceptance test of the existing atomic own transaction, not a new
executor for durable native pending generations. No production fault
switch, physical policy baseline, native dependency or opaque-record
writer was added.

## Exact independently retained source

The tiny clean-room configuration contains one language, one empty Enum,
and one Enum with three ordered generated values. A previous native export
measurement retained both canonical trees, with manifest SHA-256
`2e8ae673dde9af814015df92b7047e654003b903f216007acbdfcd4763c437e7`.
All five files per canonical tree were rehashed against that immutable
manifest before and after our tests; all matched. In particular:

| File | 8.3.27.2214 SHA-256 | 8.5.1.1529 SHA-256 |
|---|---|---|
| Configuration.xml | `6e99e47502f783a53b2ef17db12701b4904b45a4c5b914ed189e1a4f696ecac7` | `ba626554feb7132b983ff261fb1c767834706aa621d4a1879add5f1a2bdabe79` |
| Empty Enum descriptor | `aaec75db991b1878279331f0b91bf699a2c915ca01abdfc0b1b42020bbbadcd9` | `054d0541ae4d6afe1860cad4810f9ecbe6558207ee93af135b99fabfc4846bfb` |
| Populated Enum descriptor | `57048d2d6f4c0980a423262e2d630fd7582c9aa50218b59dfb4049fa13657e30` | `fa843b7c6c03fc2b332a8083d5b42f4a536bf4507b913d2f6d48564772ae4953` |

The earlier minimal input to that historical fixture omits the native
default `ChoiceMode`. A first own 27 XML import of the minimal tree was
refused before publication with `2 Enum | descriptor | no <ChoiceMode>`
(exit 101 from the harness); the own empty database was immediately
dropped. The independently retained canonical exports contain
`<ChoiceMode>BothWays</ChoiceMode>` and preserve the same Enum/value
identities. The subsequent acceptance uses those canonical inputs. The
separate minimal-XML intake limitation is not described as a repair failure
or silently fixed by guessing a default.

## Actual loopback SQL Server acceptance

SQL Server 17.0.1155.3, Windows integrated authentication, explicit local
test certificate acceptance only, Rust 1.95.0. No platform executable,
Designer or EDT was invoked. The absolute own CLI with empty PATH, explicit
profile and an empty test settings file was SHA-256
`bf48ccd81b5a89f88177f86d08c9107010797ac2f7e7557a934dd0701c36a160`;
the test executable was
`03aeba2b8dded2035da7ae8f548038df5d58c08825e531d635064d1b4fde8414`.
The harness creates an empty database with its MDF and LDF inside its own
unique temporary directory, and uses only own CLI create/import/repair/apply
for configuration operations.

The actual shared planner renders its ordinary typed first transaction
from the live stage. The test inserts exactly one intentional SQL exception
immediately before COMMIT, after all original successful DDL, generated
record insertion, snapshot and postcondition statements. The original
transaction's own CATCH/ROLLBACK executes. The test requires the exact
exception diagnostic to establish that the failure point was reached,
not a planning refusal or a different precondition error. There is no
hand-written NG phase or substitution of opaque stage/service records.

| Acceptance | 8.3.27.2214 | 8.5.1.1529 |
|---|---:|---:|
| Own create and canonical XML import | PASS | PASS |
| Actual postconditions reached; injected pre-COMMIT failure | PASS | PASS |
| Exact unchanged six-table snapshot and 72 retained relations (IDs, exact row count, columns, index keys) after rollback | PASS | PASS |
| Durable pending NG count | 0 | 0 |
| Both API and public CLI repair no-op, exact stage retained | PASS | PASS |
| Public own apply: staged → active parts | 7 → 7 | 7 → 7 |
| New Enum tables and descriptor-exact generated values | 2 / 3 | 2 / 3 |
| Physical typed column/index shape, unchanged core physical definitions | PASS | PASS |
| Repeated own apply + repair and unchanged recovery artifact | PASS | PASS |
| Test exit, elapsed | 0, 6.66 s | 0, 7.00 s |

The seven resumed configuration parts preserve exact names, part numbers,
attributes, logical lengths and binary bodies (apart from the expected
publication clocks). The ID bytes and ordering come independently from
the original descriptor UUIDs. Final and repeat checks compare all retained
core physical identities, the two actual enum table models including index
keys, the complete configuration snapshot, and every ordered generated
record. Both subsequent CLI invocations leave the committed recovery
artifact unchanged. No production behavior was changed, so the deliberate
exception is a negative control for the transaction, not a claimed
RED/GREEN production bug fix.

### Reproduction

Compile `cargo test --locked --offline -p ibcmd-config-apply --test
mssql_first_live --no-run` and run the resulting test executable by absolute
path with empty PATH. Use the existing local Windows integrated SQL Server,
and set `IBCMD_RS_MSSQL_TEST_PROFILE` to `83` or `85`,
`IBCMD_RS_MSSQL_TEST_EXE` to the absolute own CLI path,
`IBCMD_RS_MSSQL_TEST_EXE_SHA256` to its expected hash,
`IBCMD_RS_MSSQL_TEST_SOURCE` to a verified compact canonical clean-room
source tree of the described language/Enum cohort, and TEMP/TMP to a
dedicated owned volume with sufficient capacity. Selection:

```text
first_publication_aborted_after_postconditions_can_repair_and_resume --ignored --nocapture --test-threads=1
```

The ignored live test provisions and verifies deletion of only its unique
database and owned files. Missing, unexpected or active database files
refuse cleanup instead of killing another session or dropping an
unclassified database.

The exact final test compiled successfully. Narrow strict Clippy
(`cargo clippy --locked --offline -p ibcmd-config-apply --test
mssql_first_live -- -D warnings`), `cargo fmt --all --check`, the staged
physical-adapter policy guard, `git diff --cached --check`, and
`npx --yes @fission-ai/openspec@1.6.0 validate
replace-native-configuration-operations --strict --no-interactive` all
passed, with the unchanged policy baseline. Root full merge gates are
separate from this component evidence.

## Historical recovery boundary

The retained checkpoint c93eb3d03 has seed/recovery manifest
`a81e07b593920e3b100a7d1c52800221f7ff409e0d290f235ab8428b7bab3d7f`.
Both MSSQL cases ran
`genuine_seed_first_rehearsal_apply_repeat_metadata_refusal_and_exact_recovery`
on own stages (24.34 s / 24.58 s). Reading that exact historical test
source proves it performed dry run, explicit rehearsal rollback, committed
apply, unchanged repeat and guarded restoration from an own recovery
artifact. It did not capture a durable, interrupted native NG phase.
The related historical held-artifact manifest
`73a7fea14c81e5ba3fbf0c65744d1b2e621fe51320c291aa09cfe50ad9f28d5d`
also measured committed own artifact restoration and catalog drift refusals.

Other retained MSSQL interruption manifests from both profiles describe
large Coverage generations (hundreds of pending NG tables and thousands of
staged parts), with old backup SHA receipts but no retained matching
interrupted backup located. No matching ordinary small MSSQL native
interruption preimage was available. Do not treat own pre-COMMIT atomic
rollback, historical artifact replay, or these broad historical receipts
as acceptance of legacy pending statuses. Such recovery, PG EDS and other
unproved seeded/late generations keep #884 open.

## Per-cycle custody and cleanup

Every independently generated SQL database had 16,777,216 allocated bytes
and both physical files precisely inside its owned F: scratch directory.
All four database names were checked absent in SQL Server after cleanup
and their MDF/LDF files were verified absent. The runner checked source
SHA hashes before/after and did not modify an original fixture.

| Cycle | Owned DB suffix after `ibcmd_rs_05_884_` | Removed scratch bytes beyond database files | Result |
|---|---|---:|---|
| 27 minimal XML | `c25a1a4a1b4243f382f7480cefaea827` | 2 | DROP + scratch/root absent |
| 27 preliminary canonical | `6f646955b8df466983104a0dcdf84e32` | 10,907 | DROP + owned DB scratch absent |
| 27 final | `f5ca92ad01ab4feeb6b2a798721e0d86` | 113,894 | DROP + scratch/root absent |
| 85 final | `b1d3e44be70e4463b0f94588084dcc48` | 113,928 | DROP + scratch/root absent |

The preliminary canonical cycle discovered default recovery output under
the separate runner TEMP root. That exact root
`F:\ibcmd-884-next-live27canonical-20261207` contains 102,997 bytes
(`changed-preimages.json` 97,901 B; `manifest.json` 4,770 B;
`README.txt` 326 B); removal was blocked by execution policy. It was
verified owned, without reparse points or matching running test processes;
the database is absent. No bypass was attempted. The final harness gives
each CLI subprocess its own fixture TEMP/TMP, so both subsequent cycles
removed the recovery artifact together with their owned scratch root.

Free bytes (C, E, F), measured before and after each live cycle; shared-disk
measurements also include unrelated concurrent processes:

| Cycle | Before | After cleanup |
|---|---|---|
| 27 minimal | 34,539,433,984 / 270,525,546,496 / 257,363,111,936 | 34,594,942,976 / 270,525,546,496 / 257,362,239,488 |
| 27 preliminary | 34,587,676,672 / 270,525,681,664 / 258,823,680,000 | 34,550,554,624 / 270,525,681,664 / 258,809,303,040 |
| 27 final | 34,551,877,632 / 270,525,399,040 / 258,924,589,056 | 34,586,320,896 / 270,525,399,040 / 258,892,898,304 |
| 85 final | 34,585,956,352 / 270,525,399,040 / 258,848,337,920 | 34,547,953,664 / 270,525,100,032 / 258,854,473,728 |

The temporary sealed own CLI copy was verified with the same SHA before
and after these runs, then deleted (132,605,952 bytes, absence checked).
Only the compact committed evidence and test source are intended to remain,
apart from the specifically recorded policy-blocked 102,997-byte output.

## Independent review follow-up

The initial acceptance hashed only the recovery manifest after both
repeated commands. The test now requires the exact regular-file roster
(`README.txt`, `changed-preimages.json`, `manifest.json`) and each complete
file SHA-256, verifies the manifest's `preimages_sha256` against the
actual preimage bytes, and binds its committed first-publication kind and
database. It compares the entirety of that receipt after repeated apply
and again after repeated repair. Before provisioning and cleanup the
complete scratch ancestor path must remain ordinary and unlinked; before
the non-forced DROP both database file paths are required to be ordinary
files and the existing SQL session-visibility gate must authorize an
actual zero-session census. There is no permission change.

The amended **exact** harness SHA-256 is
`0c56671baf39530c0484be881aa52d59055e413ff59d81e1ebe75e1635b802a8`.
The same separately held master CLI retained SHA
`bf48ccd81b5a89f88177f86d08c9107010797ac2f7e7557a934dd0701c36a160`
before and after. Both exact live cases passed again with the strengthened
proof and unchanged original canonical source hashes:

| Exact profile | Exit / elapsed | Owned DB suffix after `ibcmd_rs_05_884_` | Cleaned scratch |
|---|---|---|---:|
| 8.3.27.2214 | 0 / 6.35 s | `0bec13ccd7b94ce89db4d518c4d81298` | 113,892 B |
| 8.5.1.1529 | 0 / 5.58 s | `3a752c3f045b4285b5101f86c61dc0dd` | 113,926 B |

Both 16,777,216-byte databases and their exact MDF/LDF were deleted and
checked absent. Each nested fixture directory is absent; the empty
27 runner directory `F:\ibcmd-884-artifact-review-live27-20261207` contains
zero bytes and its removal was policy-blocked (ordinary, no matching active
process), without any bypass. The 85 run reused the still-needed empty
compile temporary parent and removed its complete nested fixture.
Free bytes before/after each cycle (C, E, F):

| Profile | Before | After |
|---|---|---|
| 27 | 34,619,748,352 / 270,521,839,616 / 258,418,552,832 | 34,617,036,800 / 270,521,835,520 / 258,418,552,832 |
| 85 | 34,617,028,608 / 270,521,835,520 / 258,418,585,600 | 34,615,320,576 / 270,521,835,520 / 258,418,585,600 |

The amended exact harness also passed compilation, narrow strict Clippy,
workspace formatting, the unchanged staged physical-adapter policy guard
and strict OpenSpec 1.6.0 validation. The original user source and legacy
recovery admission boundary are unchanged.
