# Initial AccumulationRegister publication — #900, 2026-12-06

## Scope and proven route

Base `fbe516672225d39496388e39a0971ad45b4dff7d`. RED
`e8104a50ccd7a1ddcf9423174351c337a3e61dca`, production fix
`516464165b7fda6b74ccfd752c30b20e0e998dc7`, final code/test candidate
`46b1207c9e2279cf5bafc20e8124afe6cde59501` (tree
`375db14b41a8fc8c6b3033bc6e49eac3ab9bb62a`), and equivalent test-only
lint correction `1d6bba51899474bf388fb0455611863b2d627f78` (tree
`535f48a1418fbdbb211165bcc54739f9a9753c87`). Public fixture gitlink
`e059932b527bc6e7e3f33916a30c225039076588`; only a small verified subset
of its XML was copied to the disposable worktree (117 files, 418,428 B).

The portable first-publication plan materializes independently measured
ordinary balance and turnover registers: zero/multiple dimensions, numeric
and Boolean resources, attributes, measured dimension/attribute indexing,
recorder membership, single and polymorphic recorder fields, movement and
totals relations, turnover aggregate relations, and balance totals splitting.
The same plan binds allocation numbers, DBNames, DBSchema, registry,
NamesTables, TypeIndex, TypeSets, XDTO data and record/set/key types,
Synonyms and owner map. Initial split balance options carry exactly one
nine-cell typed seed per applicable relation; the register identity uses
measured GUID byte order. The logical minimum date is 3999-11-01, written
as File BCD, unshifted PostgreSQL timestamp, or checked once with the
MSSQL year offset. Catalog, Document, Enum, Constant and InformationRegister
phases retain their existing ordering. Closed descriptor/owner validation
rejects missing recorders, invalid identity/type bindings, unproven LOB keys,
plain-indexed split totals and unrepresented descriptor properties before
publication. No dependency/vendor/instance/security/license changes.

## Independent historical basis (not new platform runs)

The preceding draft measured `a528cc262`, `ac13cc273`, `8ac79f620` and
`6de599aff`. Its committed `initial-accumulation-registers-20261203.md`
records 34 independent native stages on 8.3.27.2214/8.5.1.1529, of which
32 had valid exact plan and own File results and two malformed counted
versions rows were refused. Reported successful comparison inventory:
471 physical definitions, 260 accumulation relations, 512 service rows,
four split option seeds, 54 separate recorder owner-map observations.
Retained historical manifest SHA-256
`c3cb661a49edceb301316bd46b03dafd1119dd78f8b560422a9b46c53fc2e9f3`,
owner-map SHA-256
`11ffa2f3c6dfa99e4ee8c31d81f0c0b150eaa9c16f174fde9d3ac7f7ddc9c29f`,
final historical replay executable SHA-256
`7e71245b20c72fe1a833c25b6cef343ae2b6e840901c8ac3264d5eaec60e8042`.
Those controls are retained in their historical evidence locations; no
new platform executable, Designer or EDT CLI was used here. The present
base does not admit the historical broader shared-attribute and Sequence
cohorts. No unverified widening has been copied.

## Current RED/GREEN and backend checks

RED: `cargo test --locked -p ibcmd-restructure-engine --test bootstrap
accumulation_registers::accumulation_register_first_publication_builds_movement_totals_and_options
-- --exact` failed on the four positive plain/all-profile cases because
`first-application schema/service generation for AccumulationRegister is
not implemented`. New negative controls bind the exact malformed member
index, resource type and generated identity, plus absent recorder and
unindexable LOB dimension, without changing staged input. The fixture
writer sorts `Document.RegisterRecords` by UUID (the exported set order);
the first actual File run refused the noncanonical authored list without
modifying its input stage. No `--no-verify` bypass was used.

Current candidate results (all passed):

| Command/suite | Result |
| --- | --- |
| `cargo test --locked -p ibcmd-restructure-engine --test bootstrap` | 57/57 |
| `cargo test --locked -p ibcmd-restructure -p ibcmd-restructure-engine -p ibcmd-schema --lib` | 71 + 169 + 137; 3 existing ignored |
| `cargo test --locked -p ibcmd-config-apply --lib` | 248/248 |
| `cargo test --locked -p ibcmd-config-apply --test first_publication` | 9/9; the new register control checks 16 shapes × 2 profiles × 3 backend clocks, 84 accepted plans and 12 refusals |
| `cargo test --locked -p ibcmd-config-apply --test postgres_existing_protocol` | 4/4; new register peer 2 profiles × 7 cases; final rerun 28.21 s |
| `cargo test --locked -p ibcmd-rs --test integration --no-default-features file_infobase::own_file_first_accumulation_register_publication_xml_and_cf_both_profiles -- --exact` | 20 actual File publications, plus 20 no-op repeats; final 47.41 s |
| `cargo test --locked -p ibcmd-rs --test integration --no-default-features file_infobase::own_file_first_information_register_publication_xml_and_cf_both_profiles -- --exact` | Existing register helper regression, 9.45 s |
| `tools/validate-physical-adapter-policy.ps1 -RepositoryRoot .` and `-SelfTest` | Passed; exactly one new empty baseline path, no occurrence allowance |
| `npx --offline --yes @fission-ai/openspec@1.6.0 validate replace-native-configuration-operations --strict --no-interactive` | Passed |
| `cargo clippy --locked -p ibcmd-restructure-engine -p ibcmd-restructure -p ibcmd-schema -p ibcmd-config-apply --all-targets -- -D warnings` | Passed after equivalent test-only let-chain correction; full protocol suite rerun |
| `cargo fmt --all --check`, `cargo xtask affected --base fbe516672225d39496388e39a0971ad45b4dff7d`, `git diff --check` | Passed; affected lists four crates and the File integration suite, with the grouped full `xtask ci` gate still required |

The actual File test covers all simple registers, typed turnover members,
split members, indexed ordinary balance and colliding multi-recorder
cohorts on both profiles, through strict own XML import or own CF save/load.
All complete Config/ConfigSave bytes, schema and 17 service payloads
agree with the portable plan and both import routes; the output tree
matches the staged export (only ConfigDumpInfo.xml excluded for its own
generation data). Each write uses the existing guarded File mutation,
which checks every field/index definition and complete records after
write before private-candidate publication. The test independently reads
the stored rows, ordered indexes and index prefixes, verifies all record
indexes, compares the exact initial option row and BCD date, preserves
the before-image backup and checks repeat byte equality.

The shared cross-backend plan tests compare exact schema/services/seeds
under all clocks and validate every positive table in both SQL renderers.
The MSSQL first executor test binds the exact INSERT values, year offset,
ordinary table constraints, held row-count/whole-row proof and ordering
before commit or rehearsal rollback; a failing receipt retains recovery
evidence, and repeat/refusal keep prior semantics. The PostgreSQL
synthetic wire peer exercises actual `postgres_apply::apply` with a held
transaction, verifies all created-table/index DDL and exact nine bound
parameters, independent expected GUID/date, complete typed readback,
rehearsal, wrong insertion receipt, changed/missing/extra row, a failed
COMMIT completion receipt and no-op repeat. It retains the complete plan and physical
postimage on commit attempts, and proves unrelated service rows remain
unchanged. No real SQL database was contacted. These are protocol/control
proofs, not live MSSQL/PostgreSQL parity. Current ordinary File/SQL first
routes only; existing/populated restructuring, application-level runtime,
unmeasured shared/declared-type combinations and other metadata families
remain outside this increment. #817 is not complete.

## Resource custody

All files and test databases were private, tiny and disposable, using
`F:\ibcmd-900-initial-accumulation-register` and the sibling `-target`,
`-tmp` and `-policy-tmp` directories, initially absent. Initial F reserve
was 255,934,709,760 B free; the stipulated minimum was 50 GiB. `-tmp`
used test Drop guards for per-case source trees, 1CDs, backups, exports
and SQL recovery records; each cycle checked zero residual children,
including the RED/refused cycles. The empty root's conditional cleanup
command was technically blocked; it was reused for the immediately
following run, then removed and absence verified. No database server
or platform instance acquired resources. Temporary policy/npx generated
a 1,472,560 B node compilation cache (572 files); no reparse points or
active owned processes, removed and absence verified immediately.

The last targeted runs used the same reusable build cache, with F free
after each cycle: 243,838,500,864 (initial positive File),
235,392,544,768 (bootstrap), 234,720,206,848 (apply lib),
234,182,807,552 (publication/protocol), 233,167,867,904 (lower libs),
222,791,188,480 (shared IR File), 233,374,175,232 (final AR File),
234,105,917,440 (Clippy), 233,806,741,504 (final PG protocol),
233,038,995,456 (fmt/affected). Concurrent workers account for changes
unrelated to this resource ledger. The owned target was measured at
21,868,140,612 B, 22,258 files, no reparse points and no owned build/test
processes; `cargo clean --target-dir` removed all 22,258 files (20.4 GiB).
Verified target, `-tmp`, `-policy-tmp` absent. C/E/F free before removal:
30,046,224,384 / 270,432,382,976 / 232,592,785,408 B; after target cleanup:
30,045,888,512 / 270,432,382,976 / 252,507,320,320 B. The isolated
worktree contains about 106 MB including verified pin subset; its
branch and compact evidence are retained in git. Final worktree removal
and absence receipt are issued after the evidence commit.
