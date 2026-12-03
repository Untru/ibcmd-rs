# Initial Report/DataProcessor and composed first-publication checkpoint

This checkpoint implements the measured Report and DataProcessor registry,
form, member, module, presentation and MainSchema template cases, and
composes them with InformationRegister, Sequence and DocumentJournal. It
does not certify all valid descriptor layouts, imports, modifications or
the complete #817 lifecycle.

## Test-first and composition fixes

- `59fb03cc7` contains the initially failing public-family tests.
- `2f85df17e` adds independently observed combined failures: native owned
  forms are inserted after each owner in the localized presentation cache;
  native information-register relations receive numbers before sequences.
- Preserve localized values from their stored header/presentation nodes
  rather than obtaining them through XML normalization; the same verified
  descriptor codec provides template service facts. Order allocation,
  NamesTables, XDTO, TypeIndex and help entries by measured native phases.
  Do not branch on individual object names.

## Immutable clean-room controls

Both profiles (8.3.27.2214 and 8.5.1.1529) are represented. Replay used the
exact compiled artifacts and read-only saved native File stages; the
candidate never invoked native tools. Of 163 captured cases, all 158 valid
stages matched DBNames, complete DBSchema, every one of 16 service cache
rows (2,528 total), promoted CONFIG and the created relation inventory.
The other five repeat native malformed versions pair-count failures (two
DocumentJournal cases on 85, two roles-all cases on 27/85, and one Sequence
record-set module on 27). The planner refuses these without normalizing
the invalid stored data. They are not counted as parity passes.

The 28 physical File proofs (24 standalone or composed Report/DataProcessor
cases, two extended mixed-family controls, two multiline presentation
controls) matched every created physical field/index definition and all
generated records, including all 448 service cache rows, names/schema and
configuration promotion. All original-stage backups and repeat no-op
hashes matched. Native references were already frozen; PATH was empty
for candidate runs.

MSSQL and PostgreSQL each completed independent first-publication,
rehearsal/no-mutation, repeat/no-change, stale recovery refusal and exact
recovery tests on both profiles. These used own-created disposable databases
and hash-verified synthetic native File ConfigSave transferred through a
lab-only typed stager, not XML-import acceptance. Candidate PATH was empty.
On each target, the tests checked the native-parity planner's 28 information
register relations, two sequence relations, one journal relation, all
index counts/uniqueness, empty registration tables, complete active
configuration, DBNames, all sixteen service caches and published schema.
Each owned SQL database was dropped after its sealed receipt.

134/134 bootstrap tests passed. The physical-adapter policy guard passed
without a new allowance for the composition fixes.

| Laboratory receipt | SHA-256 |
|---|---|
| integrated-v2-replays/summary.json | 7113959b493362d0ebe07ad1caf760c6a68fbb0a2a40904d4cdc60facd99dd8a |
| integrated-v2-own-file/summary.json | 8fb70f3ad84d363a185d1fc7708db38054391e8fe095a425bc3eb845a08361fe |
| integrated-v2-bootstrap.log | 7f3e7a86fee9d42d326aa8c472f8d66c08de5e9916f24b9c90818df7e6ceb5f5 |
| integrated-v2-policy.log | b40fcc951a5cd09672416afd034906ff4743c8939439c8b6071ca166f47e6d07 |
| integrated-v2-artifacts.jsonl | 37c5b3ed568728e68b213d3d859613d61974f6c28b96687d65117c4e7a1a40e5 |
| integrated-v2-live-artifacts.jsonl | 0440df5b02b7ed3cf2f7664c9731b69deaed33702b8f80514d2091b647e0d514 |
| integrated-v2-native-replay.exe | fe2c0d990a6e0856a81fe4e229be6fa41252ea9e8847d093e6f78f9dcb09d607 |
| integrated-v2-own-file.exe | 8152a052bc7e9cedb15c4a9fb4561c58fb52a27bb641cbfef69aa404d74b5a0f |
| sql/09cf4939/manifest.json (MSSQL 27) | 31b0ea0a77088607cd70c164c455e91378f799d7d12c7b60c4530215a05e7aed |
| sql/e5e35bf1/manifest.json (MSSQL 85) | 5cbd0d026cff24382d71e4c47f1682e8238fe530e90c4b5f31b21f160079e4ec |
| constant-sql-postgres-bae4410a/manifest.json (PG 27) | 37c69dd67e2a57ac7fbf02c9e24f01bf850d9f26963cf9df04da2bfcd9ac594a |
| constant-sql-postgres-08d1fa5d/manifest.json (PG 85) | c1ca6d26274b518e0707146461af0ecd56baef08997865bf4346216ae4a86549 |
| coverage-first-apply-preflight-integrated-v2.json | 8b135639aa58b93d2aed575c5ba77995376def6d6a7e976907de0b149cc766e3 |

The full combined Coverage stages (both locales × both profiles) still
refuse an InformationRegister descriptor roundtrip layout. This is a real
remaining valid-input implementation gap, not an accepted restriction.
Task 6b and the end-to-end task 8a remain open.
