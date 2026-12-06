# First InformationRegister publication (#895)

Base: `aad4a088553313f965c1bc90f1d3ac4b35e99925`.
RED: `0f8a89bfe4b8687a60493af2b95fb3d292bf3dd2`.
Candidate: `5c23bbd320d3e08213055b4bea67bbbd87ca41a9`
(tree `19b12c9f306d946e364cf51eedaa86134aa46faa`).
The source fixtures are the generated public `1c-fixtures` pin
`0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`; no raw database or source copy
is added to the repository.

## Recovered evidence and implementation boundary

The historical native replay at `a6219826701bace90cacd3841b4d5cd0316d9951`
compared 18 staged configurations, 288/288 SI rows, 134/134 empty register
relations and exact File descriptor/index layouts on 8.3.27.2214 and
8.5.1.1529. Its aggregate report SHA-256 is
`02738B5B4DFECE6D86DBD555351ED77BF45D83926A6EE82C3C27F392776F773D`.
The later dormant descriptor projection record (`98635633c`, report SHA-256
`ba65dce277c69e9e83d6e632cd43dc72abfd7c190c353a5fc306b425ac4e1faa`)
measured the hidden empty-string and ineffective period-filter encodings
on the four frozen Coverage profiles/locales. These are historical
independent measurements, **not newly executed native comparisons**.
The current narrow implementation composes with the reviewed first-plan
and storage executors; it does not reintroduce the historical unverified
or unrelated family admission. The shared schema owner generates
register keys, physical relations and bounded type domains; the typed
XDTO writer uses the existing standard property helpers. No new policy
allowance is introduced (one empty scanner scope record only).

The current source cohort contains plain registers, day/second without
totals, nonperiodic dormant slice flags, month/quarter/year/day with both
totals, independent and single nonperiodic Document-recorder registers,
ordinary resources and attributes with alias and BinaryData fields, and
five localized presentation variants. The combined source has 23
registers; the Boolean-resource fixture excludes its separate owned
command and does not add a FunctionalOption. One-sided periodic totals
do not have a separately replayed native control in this increment; the
first and last backing layouts are derived from the measured shared
option and separate slice relation contracts. Report/DataProcessor,
common attributes, options bound to register resources, additional
indexing/master keys, missing/multiple/periodic recorders, no-dimension
layout, history, forms, help and owned commands remain out of scope.

## Verification

The RED command
`cargo test --locked -p ibcmd-restructure-engine --test bootstrap information_registers::initial_information_registers_cover_measured_independent_periodic_and_recorder_relations -- --exact`
failed in ten combinations (five source cohorts × two profiles) specifically
at the missing InformationRegister first-plan admission. The full current
engine bootstrap suite passes 46/46, including all ten positive
combinations, the malformed/unmeasured preflight controls, and dormant
alias/primitive FillValue/period-filter projections with unchanged staged
bytes and exact schema/names/16 SI equality against the clean control.

| Exact candidate command | Result |
| --- | --- |
| `cargo test --locked -p ibcmd-restructure-engine -p ibcmd-restructure -p ibcmd-schema --lib` | 169 engine passed (3 existing ignored), 67 restructure passed, 136 schema passed |
| `cargo test --locked -p ibcmd-metadata-model --lib metadata_model::registers::tests` | 6/6 |
| `cargo test --locked -p ibcmd-metadata-model --lib empty_string_fill_value_follows_the_declared_type_in_both_attribute_readers` | 1/1 |
| `cargo test --locked -p ibcmd-restructure-engine --test bootstrap` | 46/46 |
| `cargo test --locked -p ibcmd-config-apply --lib` | 244/244 |
| `cargo test --locked -p ibcmd-config-apply --test first_publication` | 8/8; new test exercises 30 profile/cohort/backend-clock plans |
| `cargo test --locked -p ibcmd-rs --test integration --no-default-features file_infobase::own_file_first_information_register_publication_xml_and_cf_both_profiles -- --exact` | 1/1, four actual File publications, 11.95 seconds |
| `cargo clippy --locked -p ibcmd-restructure-engine -p ibcmd-restructure -p ibcmd-schema -p ibcmd-metadata-model -p ibcmd-config-apply --all-targets -- -D warnings` | Passed |
| `cargo fmt --all --check`, `git diff --check`, physical adapter policy, policy self-test and strict OpenSpec validation | Passed |

The File test uses only the candidate binary with isolated settings and
the platform absent from PATH. For each profile, it creates a disposable
database, imports the generated XML (normal verification), exports the
stage, binds the complete source to the candidate plan, publishes, checks
17 decoded Params payloads (16 SI + DBNames), exact published schema,
complete active-row inventory, empty ConfigSave, all created tables and
their physical indexes, and staged/active source trees excluding only
ConfigDumpInfo.xml. The backup is the byte-identical preimage. Repeat
apply preserves the published file and backup bytes. Save active as CF,
create a separate disposable database, load the own CF, and repeat the
apply/export checks. The XML and CF routes yield equal decoded 17 Params
payloads, schema bytes and exported trees across each profile.

The shared planner compares created physical definitions, schema and all
17 payloads under the three backend timestamp domains, preserving the
source and unrelated rows, promoting the stage and refusing source drift.
The PostgreSQL and MSSQL result is a synthetic shared plan, not a live
SQL execution or transaction receipt. The complete mandatory grouped
integration/CI gate belongs to the final integration candidate; this
component did not run the full fixture corpus.

## Resource custody

Only a temporary owned worktree, target, two unique F temporary roots,
and 103 pin-verified XML files (392,339 bytes) in the worktree were used.
The scratch guard removed each disposable test base, its backup, generated
XML, CF and settings immediately on return. The actual File and subsequent
verification runs confirmed the temporary root absent; the policy
self-test's separate temporary root was also absent. No SQL connection,
platform process or private configuration was used. Build cache was
retained only for the next immediate verification step and then removed.
The two isolated temporary roots were absent after each run (no remaining
databases or exports; transient per-base peak sizes were not separately
sampled). The owned target contained 4,124 files / 3,163,339,376 bytes
immediately before `cargo clean`; there were no matching active build or
test processes and no reparse points. Cleanup removed all 4,124 files,
and the target path was verified absent. F free space was 253,381,566,464
bytes before cleanup and 256,217,157,632 afterward (other agents' parallel
activity affects the disk totals). The owned worktree, 6,321 files /
105,642,437 bytes before the final evidence commit, is removed after this
report is sealed; only Git commits are handed off.
