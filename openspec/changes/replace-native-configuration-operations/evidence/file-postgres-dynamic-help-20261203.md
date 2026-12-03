# File/PostgreSQL retained owner Help dynamic publication

## Independent exact-build native measurement

Both 8.3.27.2214 and 8.5.1.1529 were measured on the same small generated
retained Catalog/Document Help fixture. The File stages are 3.60–3.66 MiB;
the PostgreSQL compressed backup stages are approximately 0.24–0.25 MiB.
Each native invocation uses a private data directory and only disposable
database copies. No typical application configuration was needed.

| Profile | Native force/auto/disable matrix SHA-256 | Same/other owner continuation/fold SHA-256 | Same-path warm File confirmation SHA-256 |
| --- | --- | --- | --- |
| 2214 | `43caa72ed479504bd14637e36d8865e35a159ef528f6886bdd0e70f9303cbe49` | `c273928d223eb69855eddcfc3aa273fedfc6d34c12d5279dc6c929fab1febdcc` | `2ccac26460fa10355eeefc1068591c15b16594a6533429a917d46b8977a9a5ad` |
| 1529 | `bad31e581e01669dd338484ebcbcf6b9a1094375cd98bce92ce105c5e6e2e142` | `4d155e3f9230d397e74db0ece96ffa1ba997065acc3e50997c00fc34daaafa58` | `3817e59739069384d3c69c745164a9e1124cb7d73f161f8bbe9c809dcfe9285b` |

In both backends and both builds, the native five-row retained Help stage
with `--dynamic=force` creates three CONFIG aliases, sixteen Params SI
aliases and both dynamic markers. In the stopped database, `--dynamic=auto`
and `--dynamic=disable` publish directly and create no aliases. All six
mode/backend controls per platform succeed; an empty repeat preserves the
complete logical service state. A second force (same owner) has six CONFIG
and 32 SI aliases, and a third force (another retained owner) has nine
CONFIG and 48 SI aliases. Prior aliases remain physically immutable.
An empty exclusive stage does not fold the history. A nonempty retained
Document Help exclusive stage folds all three generations, promotes the
effective owner rows with their original complete headers, publishes the
current stage, removes every alias and marker, and renews the ordinary SI
epoch.

Native CONFIG alias headers and in-place root/version rows exactly match
the staged physical headers. The ordinary versions payload remains
untouched while force publishes the versions alias. Both previous marker
Creation headers are retained and their Modified headers renewed on
continuation. Every new SI alias has fresh equal Creation and Modified,
ordinary SI records remain unchanged, and the raw siVersions map renews all
sixteen unique GUIDs with Creation retained. The mobile ring prepends one
new token and renews both headers.

For File and PostgreSQL, the first cold force renews Creation and Modified
of all six master index streams. In the consecutive same-base warm
native sequence, the second and third force and the nonempty exclusive
fold preserve all six Creation headers and renew Modified. Reopening a
copied File base at a new pathname makes the second invocation cold:
Creation is then renewed even though its prior history is identical.
This environment-dependent native cache behavior is recorded separately;
our native-free storage planner follows the first-cold/consecutive-warm
measured policy, not a claim to duplicate runtime platform cache residency.

One additional native File difference was found before admitting the
planner. The initial ordinary versions map has ten declared entries
(including the generation) and omits all three embedded physical service
rows, root/version/versions. The first selected native stage introduces
exactly those three entries (thirteen total). Both SQL backends already
list the three embedded entries. All effective continuation and folding
maps thereafter keep identical inventories aside from their admitted
version deltas.

## Shared semantic planner and physical executors

The typed Help owner, exact physical-pair admission, version delta,
generation alias grammar, retained-history projection and effective
HelpProps reconciliation are now shared by the existing MSSQL reader and
the File/PostgreSQL planner. A real Help change needs the exact nonnil
distinct body version entries even when no searchable document binds
that body. Every history declares exactly one retained descriptor/body/
versions group per generation and one complete sixteen-cache SI set.
Non-HelpProps aliases must be raw copies; each HelpProps alias is decoded
and checked against the reconstructed effective source. The first File
embedded-map normalization is explicitly limited to the exact three
measured service entries, all nonnil; all later File and SQL inventories
remain strict. Partial/foreign inventory changes, malformed aliases,
unrelated service writes, mixed body/metadata changes, object lifecycle,
structural changes, extensions or registration work still refuse.

File publishes through the existing locked atomic file-replacement
executor and preserves a byte-exact whole-file backup. PostgreSQL uses the
existing complete catalog/storage snapshot and transaction, with its
existing durable exact preimage artifact and postimage-checked recovery.
The CLI force route requires the exact measured 2214/1529 platform (a
family-only setting does not grant that capability). The stopped
exclusive route may fold only the validated typed retained Help history;
the empty stage remains a no-op. This does **not** claim online
coordination with connected File or PostgreSQL client sessions, or
unrestricted native dynamic apply.

The earlier exact candidate refused all four independently restored
first force File/PG stages (no changes, File bytes unchanged). Receipts:
`b830399b62ff12de6da4f9caa6a9bc0d7ff09a9b3b431158b1efd070e422fc4d`
(2214), `25539cd2915991fb4fa09950b6029c4011953e3b722f6828231dedf93141d2ce`
(1529). The first portable backend attempt retained the SQL-only inventory
rule and refused the exact initial File stage without mutation (receipt
`9f518fc34a3a2f70bef1c4eddf56e4251c8c973209b08d1fdea74c77a070cde8`).
The permanent test for the measured File-first three embedded entries
failed for that same reason before the narrow fix, then passed alongside
partial/foreign/removed inventory rejection.

## Clean native-free backend replay

This is a **backend API harness** proof, not a new root CLI executable.
The harness links the actual `ibcmd-config-apply` File and PostgreSQL
executors, from clean commit
`4e701a86818527e84f2435123f47aa9a0b823b11`. Build-info reports that full
commit and dirty=false. Harness executable SHA-256:
`aa425c2e567c5821c0eccd2ae4e9461724eec33d7569a529f1456ee29ef12ff9`.
Harness source SHA-256:
`722635655f2121680a50112a24419d53e0ea7aafa4d3266c3caf7fc4d6f239be`;
the replay v2 harness script:
`2111ef3f2eec39f0efc7186bb2fe924cd9989431d8f6a92f82b3df9e7e5301e3`.
The exact linked config-apply rlib:
`e0dd6d059422c48b6f2b14dc45439694cece11a00f6ccfcc67832f8c6e4d36f8`;
Cargo artifact manifest:
`c758e2b1f52d6a92b30fe8c831294a9e10ea6d097f1e5941e861f5b25f1f11ab`.
The candidate environment contains no platform/EDT discovery variables
and no PATH. Recovery calls the actual backend API. Each File stage
is an exact copy, each PostgreSQL stage an independently verified restored
backup; all ten owned PostgreSQL databases are dropped after the result.

| Profile | Backend | Control | Sealed receipt SHA-256 |
| --- | --- | --- | --- |
| 2214 | File | first force | `0a0204e81a1adcf3e84704a9e236bccb9d09a2c279e7d734918c5950301a5d27` |
| 2214 | File | second same owner | `119959ef316d024c9e7b1a09ff7492bd1177c3c77da54f1f6e520d917a1b29de` |
| 2214 | File | third other owner | `8f43af17bf49ba43adddec21309ed2afe9fc79be160c16b337c7365457f0e081` |
| 2214 | File | staged fold | `96dd768a9cb1c876b93c91349a8b5e4a6a8102a2799d89cfe0a72e8675cc7852` |
| 2214 | File | empty fold | `4fc23ec1aa8ef594cdb9d1052edca731cc499ad498d14e10f11940b3ae6d8df8` |
| 1529 | File | first force | `5dc1c2c10db8e3cad0931f07ee1f4e6fd7dfd4313731b3886a85e7b2cd59e8eb` |
| 1529 | File | second same owner | `cba84ea0b8d033a1bb0d32ae12be4427d9c438f83e255d8ef721e0c20b0f98e7` |
| 1529 | File | third other owner | `675dca4cbba371bdc3e11acf6c7bdb32a997d4c9a6c4aee903b3b2f021a2066c` |
| 1529 | File | staged fold | `1ca24d8d2920e04b490061ef55beb0facfc800bffc4b72d24bb35600818e476e` |
| 1529 | File | empty fold | `d9dd398729b3e3325c81b72e155a5567a610c6c93514ed4adca360b665a10b1d` |
| 2214 | PostgreSQL | first force | `0754e6ed6246710171368183bfdb63404c124ce010177a799cc3ba9cfbbcb540` |
| 2214 | PostgreSQL | second same owner | `da3eb918a270e86010a115c8c9a30fcd48363f7cf517c54a7b536bcd7113d22f` |
| 2214 | PostgreSQL | third other owner | `7eb87d09cf96a83387a92e0338715ef26d614262ebd180e21ef9dfb63976edc5` |
| 2214 | PostgreSQL | staged fold | `dd01f2a5107278da675bbdc8258a3355b332ca33edc334a37d082a94e7da4d3c` |
| 2214 | PostgreSQL | empty fold | `cc003bbcb87bdca5b33752e74751e9a20b2c04bf9befdb56e633af60b5211df6` |
| 1529 | PostgreSQL | first force | `6baca9697a526f6593b4fc3fb232ae2948174ce216b10976125a346741a17a70` |
| 1529 | PostgreSQL | second same owner | `ce908b3e38f74da4923ebb1549fcee33c70054972ad7ec37a44e852f938cc7e0` |
| 1529 | PostgreSQL | third other owner | `c3cab5179cf594c1e47c1963d97300d48ec34e2dbf3de3efafcf4164531c1ac9` |
| 1529 | PostgreSQL | staged fold | `04b02c145ef530962dd89cdd46d76d59bc72622ab26aabc31391ff7ca0b8ce3f` |
| 1529 | PostgreSQL | empty fold | `8ad997faa7a733eca8b1f7efadce90e79a2f25031d462dc00223864969ff0a51` |

All 20 controls succeed. All 16 nonempty controls have exact raw CONFIG
payloads, exact alias inventories and raw markers, exact staged/promoted
Config headers, all measured service header relations, fresh disjoint
sixteen SI GUIDs and exact schema. The prior/unrelated records remain
physically unchanged in the relevant mode. All SI and master inflated
payloads match native. The first force on each backend/build has one
HelpProps alias and four master raw deflate envelope differences, and the
third other-owner force has three master raw envelopes different; **zero
inflated differences**. The second force and staged fold have zero raw SI
and master differences. All eight File nonempty backups match the complete
original .1CD bytes and restore the exact original snapshot; all eight
PostgreSQL nonempty artifacts restore the exact pre-publication snapshot
through the actual stopped recovery API, including ConfigSave. Every
nonempty repeat is exact, and all four empty exclusive controls preserve
the complete captured native history unchanged.

## Checks and limits

The retained Config renderer test failed before implementing publication,
then passed. The permanent SI inventory test covers missing, duplicate,
orphan and changed non-HelpProps aliases. The File-first normalization
test exposes the actual independently measured three-entry difference.
The full config-apply library suite passed (305 tests, 13 historic ignores)
before the final two focused tests; all three focused dynamic tests and
affected all-target Clippy with `-D warnings` pass at the final code tip.
The newly registered guarded source file has **zero** physical-adapter
policy occurrences (only an empty path record was added); the changed
production files introduce no occurrences. The worktree's earlier base
has an unrelated bootstrap policy fingerprint, subsequently fixed on the
integrated branch by `a9422cd96`. The aggregate integrated root gate,
CLI routing/recovery smoke, native online session lifecycle and other
dynamic classes/source staging formats remain independent checks.
