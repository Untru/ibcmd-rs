# Compact own MSSQL main-fixture harness (#817)

`tools/own-task7-fixture-mssql.py` uses the immutable `1c-fixtures` gitlink
`0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`. For each exact platform, the
source is `coverage/<build>/extensions/combined-real-world/input/base`, the
independently recorded compatible main configuration for the `CovCombined`
extension. It contains eight XML files (35,864 bytes for 8.3.27.2214 and
37,006 bytes for 8.5.1.1529), nine metadata identities including the register
dimension, and no common-attribute data separator. Its separate unchanged
extension source (`input/additions`) contains 55 files and is used only for
the guarded import refusal, not as a fabricated extension registry seed.

The existing reviewed/hash-pinned SQL physical custody helper creates each
unique disposable database with explicit MDF/LDF paths on F. The candidate
then initializes it with `infobase create` **without** a default-volume
`--create-database` fallback, imports the pinned main source, applies and
exports through ordinary own commands. The runner verifies the complete
fixture source/identity census, XML semantics and raw byte match count and
the independent physical `Config.versions` binding for the complete
`ConfigDumpInfo` hierarchy. Each read operation uses the inherited full
row/catalog proof. Empty separator/extension lists and bundles on this
**nonempty main** are expected; occupied output, missing extension and
unsupported extension creation/cluster-unbound imports/applies must refuse
with the original snapshot intact. A repeated main apply must be unchanged.
No new SQL script helper, seed, authorization/tenant/licensing modification,
native invocation or scratch copy of the fixture repository is used.

This is an own-only functional and negative-control harness, not proof of
populated extension or separator lifecycle: the pinned combined fixture's
`CovSeparatedDataUse_IndependentlyAndSimultaneously` actually declares
`DataSeparation=DontUse`, and true initial separator service generation still
refuses. Extension create is not implemented; ordinary named extension SQL
writes require existing explicitly bound registry and cluster state; the
8.5.1.1529 write route is not established. Those acceptance criteria remain
open. Do not replace them with a copied or manually seeded registry.

Use `python -B tools/own-task7-fixture-mssql.py --binary <sealed.exe>
--binary-sha256 <sha> --commit <commit> --fixtures <pinned-fixtures>
--sqlcmd <approved-sqlcmd.exe>` for a read-only dry run. After independent
review, append `--execute --confirm-owned-targets`; optionally select one
`--profile` per run. The per-case 40 GiB F / 23 GiB C reserve and 3 GiB peak
guard, exact F physical custody, existing approved helper hashes and
per-case receipt/cleanup checks are mandatory.

An output becomes eligible for cleanup only after its complete tree, source,
CDI and SQL snapshot proof succeeds and the exact output identity/tree is
rechecked. Unknown/invalid output is recorded as blocked and retained;
the original verification error is preserved in the receipt. All expected
refusals compare the whole stdout/stderr envelope and exact return code
(only CRLF versus LF is normalized), not a diagnostic substring.

The first real 27/85 runs both created, imported, applied and exported the
complete main fixture (each command returned zero), then stopped on the
strict initial source comparator. The only XML semantic difference was the
generated Configuration's cross-family child order. The fixture generator
`extension_real_world_set.py:add` calls `extension_set.py:add_child`, which
appends new declarations in creation order. The independently archived
same-build `combined/native/Configuration.xml` is bound to its platform-proven
manifest's exact `configuration` file entry:

| Build | Native root SHA-256 | Native manifest SHA-256 |
|---|---|---|
| 8.3.27.2214 | `920dc43020e515ebd0f4f0dd913f964910ef9308ffa4207b4b0484664715197e` | `c2c8a24ef0116a082eda4e013a934d8aeaed2f6d7961cf2ffec1ad5b530aa7c5` |
| 8.5.1.1529 | `429f611fdaf456ba533887b35711407dbb22f17ea546b3a0f39c3a42e97d0856` | `3c0fd4e27e4a31eafce693cf8e6481b23dfa99638f230fccf572176d8b57b615` |

Both archives project the fixture families in `Language, Constant, Catalog,
Enum, InformationRegister` order. The comparator now requires the actual
root child sequence to equal that **stable** projection of the authored
source, preserving every declaration and within-family order. Other XML
fields, namespaces and order are still exact. This is not a broad sort of
both trees or a new native oracle. Offline readback of both retained actual
outputs confirms 8/8 complete semantic files, 6/8 exact bytes (one root
grouping and one line-ending-only catalog difference), and all 9 logical
CDI members/parents. Raw stored-version binding and subsequent read-only
commands were confirmed by the corrected live reruns below. Both first-run SQL
bases were dropped with verified absence (67,108,864 bytes each). The two
unbound source outputs, 37,610 and 38,752 bytes, intentionally remain as
diagnostic evidence; do not re-adopt their deletion identities. Initial
receipts: `1cf908d3e993de6d22c3d63fab236d1aac8597db91f1fca821a42b6c12a1be79`
and `2d17e8cc6be4044cc7d8d81f6fd2ab7d64ccfbd7ff2816cf9fde8b64ec64003a`.

## Corrected live reruns — both exact profiles

Sealed candidate `5f08e9fb087900da42b22aad004b3e7d1522232f`, SHA-256
`aa2e84bfc58e3a574a4067960a0751663e1e152691398f6cf7e6142c4abcde76`,
`dirty=false`; runner SHA-256
`0a0f15ded0f4b10e49cb4be7b06f5fb62e92d92f8bfca68ab020d3c20be0ca7d`.
Each independently verified source order witness, all eight semantic
source files, six raw byte-identical source files, nine logical CDI IDs and
their exact active stored-version binding. Every read/refusal was followed
by the complete independent SQL row/catalog census; the repeated main
apply left that census unchanged. No native source/program or synthetic
registry seed ran.

| Exact profile | Manifest SHA-256 | Case receipt SHA-256 |
|---|---|---|
| 8.3.27.2214 | `2ab5b1ed50126df775425e9f8a155e966c5ff0c0629a63ed7874a6ed89e18026` | `e732b75c71cce245c86ea57cb872ca7af8aacd67bb581d6d42e87c71d712ff27` |
| 8.5.1.1529 | `25c2ada279bcaee6a0d2365eb28fc33b95d785097247b7918131541f5e21517c` | `546bc946d0d0153e94d4310a1da62392956f794f282ac679fb394f98e981ac69` |

Both cases returned zero and completed all 173 command/custody/census
steps (346 total). Per profile: main create/import/apply/export succeeded,
empty separator and extension lists matched exactly on the nonempty main,
missing named extension returned the exact diagnostic, two empty extension
bundle publications succeeded (absent/existing empty destination), occupied
destination was preserved, unsupported extension create and unbound
import/apply refused with exact output envelopes and unchanged snapshots.
The final cleanup records both unique SQL databases dropped and verified
absent (67,108,864 bytes each), all own scratch removed, exported source
trees (37,610/38,752 bytes), empty bundle directories and both 43-byte
occupied sentinels removed with verified absence. This verifies reads on
nonempty main fixtures, not a populated MSSQL extension or separator
database. The two earlier blocked small outputs remain diagnostic evidence.

Offline regression passes with
`IBCMD_TASK7_TEST_FIXTURES=<pinned-fixtures> python -B tools/test-own-task7-fixture-mssql.py`:
six tests, including missing/changed source and incorrect namespace,
missing/wrong ConfigDumpInfo parent/version-binding refusal, unvalidated
output custody, unexpected stdout/stderr and the narrowly archived root
grouping (reject within-family reorder, missing, type/property changes).
Dry-run with
the exact sealed `5f08e9fb087900da42b22aad004b3e7d1522232f` candidate passed
both fixture witnesses and helper hashes. No live SQL operation, new
database, build, native invocation or F scratch was performed while preparing
the harness.
