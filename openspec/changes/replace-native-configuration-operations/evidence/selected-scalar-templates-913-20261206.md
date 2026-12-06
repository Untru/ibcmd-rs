# #913: retained scalar CommonTemplate selected File/PostgreSQL checkpoint

## Scope and immutable source

Base `77e36d4db8fb563fba757d709a9218c0c8a34cbb`. First actual File RED
`5d1f79e15a84634809200056659151889baeceb7`, initial File GREEN
`cd46a9b37f3a3dc5c285be98515538a213de94e5`, mixed-stage correction RED
`bc21e17019165f93de725d5a7dd7f6fddf063e40`, corrected code
`cdf2cd36bc8ffbce7e154ed9259a0d8acceb21b3`, tested code head with the
8.5.1.1529 SQL Server dry-plan control
`715e1b12ef72e62fa846ddaf25a7e5ddf399e4fc`.

Historical retained evidence: `367961e83` and
`9e452cea4:openspec/changes/replace-native-configuration-operations/evidence/existing-template-copy-admission-20261203.md`.
The current #896 complete inverse descriptor and scalar Source codecs
(including the canonical zero-byte BinaryData envelope) are reused,
not replaced by a new suffix/DEFLATE heuristic. The body source selection
binds the actual existing owner UUID/kind/name/type and prior non-nil
owner/body version, validates both stored frames and re-saves exactly the
prior descriptor. Full held stage and apply pre/postimage guards remain
unchanged; the complete shared graph checker independently judges the
same owner. All staged CommonTemplate bodies, even identical bytes or an
unknown extra suffix in a mixed ordinary stage, require typed proof before
the equality shortcut. Only actual changed payloads count toward an apply.

The bounded current implementation is File/PostgreSQL selected text,
binary and zero-byte binary. The existing 8.5.1.1529 SQL Server portable
ordinary executor has a **synthetic rendered-plan/preimage** test, not a
new held selected SQL Server import or actual SQL Server execution.
The generic 8.3.27 SQL Server route was not changed or newly admitted.
Keep #913 open for the complete independently measured SQL Server
selected lifecycle. No native tool, real SQL database or license/auth
change was invoked by this checkpoint. The maintainer's separate
integrated live PostgreSQL run has its own evidence; do not substitute
the synthetic receipts below for that run.

## Reproducible checks

Rust 1.95.0 repository pin, `--locked`, three jobs, dev debug/incremental
off. Public descriptor fixture pin
`e059932b527bc6e7e3f33916a30c225039076588`. The compact generated test
uses ordinary Catalog/Document + unrelated module + three template
owners, with pinned public text/binary descriptor layouts. All tests
operate on agent-owned temporary File copies or synthetic loopback peers.

| Command / control | Result |
|---|---|
| `cargo test --locked -p ibcmd-rs --test integration --no-default-features own_selected_scalar_templates_stage_and_apply_on_both_profiles -- --nocapture` on first RED | Exit 101, correct reason: selected files have no supported storage roles (`…/Template.txt`, `…/Template.bin`); the prior own first create/import/apply succeeded. |
| Same test after initial implementation, then extended controls | PASS, both 8.3.27.2214 and 8.5.1.1529: actual own File exact nine-row stage, text edit, nonempty binary → zero-byte and zero-byte → nonempty, unchanged descriptor despite unselected comment change, exact XML bytes, unrelated active and physical `SELECTEDCONTROL` row/Params/schema retained, backup and repeat apply no-op. Wrong owner/type even `--no-check`, selected descriptor, occupied stage, corrupted stored next body and missing stage owner all refuse and preserve File/backup. |
| Same test's PostgreSQL selected import loopback | Twelve cases per profile: ordinary and bound native count-tail stage success; missing/invalid inventory, nil generation, signed root, dynamic Params alias, nonordinary relation and occupied stage refuse before copy; wrong COPY count, postimage and COMMIT-to-ROLLBACK receipts refuse. Successful body/owner/service payload set equals the actual File stage (versions have fresh identity). |
| `cargo test --locked -p ibcmd-config-apply --test postgres_existing_protocol scalar_template_commit_repeat_and_refusals_keep_complete_postimages -- --nocapture` at `bc21e170` | Exit 101, exact reviewer defect: `Platform83/Success/Some("identical-bad")` unexpectedly committed an identical malformed template alongside another changed ordinary scalar body. An initial test-only build typo (missing `Debug` derive) was fixed before this actual RED. |
| Same PG apply test after `cdf2cd36` | PASS, 11 scenarios per profile: complete publication and repeat, COPY failure, retained drift, COMMIT-to-ROLLBACK, malformed old/new frames, identical malformed mixed, identical valid mixed, unknown suffix, missing owner, reused body version. Exact complete held postimage/rollback; no DDL or Params/schema rewrite. |
| `cargo test --locked -p ibcmd-config-apply --lib exact_851529_scalar_template_uses_portable_copy_and_retains_exact_preimages -- --nocapture` | PASS; actual 8.5.1.1529 portable planner over synthetic complete source. Both snapshot guards, Config copy and ConfigSave clearing only (plus measured mobile Files update), no Params/SchemaStorage DDL, changed owner/body preimages and malformed-identical refusal. The first fixture assertion expected unchanged-header descriptor preimages; corrected the test to model actual selected descriptor re-save timestamp rather than relaxing the preimage expectation. No SQL Server connection. |
| `cargo xtask affected --base 77e36d4db8fb563fba757d709a9218c0c8a34cbb` | Full config-apply and restructure-engine crates and root `file_infobase::` integration suite. |
| `cargo xtask check --keep-going --base 77e36d4db8fb563fba757d709a9218c0c8a34cbb` on `715e1b12` | **6/6 steps PASS**: format, strict workspace crate Clippy, root all-target compile, config-apply 324 passed/2 live ignored, restructure-engine 234 passed/3 ignored, root File integration **50 passed**. No failure. The final File suite includes the corrected selected-template route and existing selected-module regression. |
| `npx --offline --yes @fission-ai/openspec@1.6.0 validate replace-native-configuration-operations --strict --no-interactive`; `pwsh -NoProfile -File tools/validate-physical-adapter-policy.ps1`; `git diff --check` | PASS. No policy baseline edit or new exception. |

The full hosted merge/manifest gate belongs to the integrated owner. This
receipt is a local exact affected gate; ignored live tests were not enabled.

## Immediate scratch cleanup

Unique owned root `F:\ibcmd-913-template-body`, C reserve 8 GB, F reserve
100 GB. The test `Drop` guards removed their disposable File databases,
source/export and recovery directories, including failures. Each cycle
then removed the unique run temp and hash-checked minimal fixture copy;
verified actual absence (an empty uninitialized gitlink directory was
restored between runs). The only owned target was retained solely for the
immediate next planned command and removed after the affected gate. No
other agent worktree, database, cache or immutable reference was modified.
Free bytes are C/F; independent parallel work explains unrelated movement.

| Cycle | Removed resources (all absent); immediate retained target | Free before cycle | Free after cleanup |
|---|---|---:|---:|
| Actual File RED | `red-temp` empty; 8 XML 22,296 B; target 2,004,108,780 B | 24,602,472,448 / 252,603,596,800 | 24,606,625,792 / 250,112,774,144 |
| Initial File GREEN | `green-temp` empty; 8 XML 22,296 B; target 2,004,245,068 B | 24,610,426,880 / 249,233,911,808 | 24,565,481,472 / 249,145,720,832 |
| First strict scoped clippy/policy | `check-temp` empty; no fixture copy; target 2,158,005,526 B | 24,563,499,008 / 249,155,780,608 | 24,602,824,704 / 248,344,633,344 |
| Expanded File/PG selected stage | `green-temp` empty; 8 XML 22,296 B; target 2,158,097,174 B | 24,598,716,416 / 248,212,115,456 | 24,603,578,368 / 248,337,362,944 |
| Peer test build error | `peer-red-temp` empty; 4 XML 4,774 B; target 2,588,329,979 B | 24,567,685,120 / 250,216,501,248 | 24,604,848,128 / 250,247,053,312 |
| Identical-bad actual RED | `peer-red-temp` empty; 4 XML 4,774 B; target 2,623,589,882 B | 24,605,843,456 / 250,296,840,192 | 24,602,112,000 / 250,235,891,712 |
| Corrected PG apply GREEN | `peer-green-temp` empty; 4 XML 4,774 B; target 2,623,780,395 B | 24,603,144,192 / 250,324,963,328 | 24,600,522,752 / 250,262,134,784 |
| Synthetic MSSQL plan first fixture | `sql-plan-temp` empty; 4 XML 4,774 B; target 2,669,601,834 B | 24,588,873,728 / 250,253,869,056 | 24,585,170,944 / 250,271,281,152 |
| Corrected MSSQL plan control | `sql-plan-temp` empty; 4 XML 4,774 B; target 2,669,743,146 B | 24,583,421,952 / 250,201,886,720 | 24,586,153,984 / 250,201,763,840 |
| Full affected gate | `gate-temp` empty; 176 pinned files 544,547 B; target 3,242,092,253 B | 24,583,811,072 / 250,068,414,464 | 24,551,288,832 / 249,129,877,504 |
| OpenSpec/policy during gate | `spec-temp` 1,474,092 B (npm-local scratch/logs); absent; no gate resource removed early | 24,587,309,056 / 249,764,564,992 | 24,580,841,472 / 249,711,398,912 |
| Final target release (verified no owned active process/reparse point) | `target` 3,242,092,253 B; absent | 24,569,651,200 / 249,055,330,304 | 24,569,507,840 / 252,005,584,896 |

Only the branch commits/evidence remain. The clean owned worktree is
removed and actual absence checked after this evidence commit.
