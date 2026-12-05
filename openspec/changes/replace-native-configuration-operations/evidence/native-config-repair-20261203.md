# Native recovery controls (2026-12-03)

This is native oracle evidence, not an assertion that every recovery branch of
the product is implemented. All writes went to disposable clean-room Coverage
or compact generated fixtures on 8.3.27.2214 and 8.5.1.1529.

## Settled state and malformed service controls

The 32 native File cases (both builds × four modes × four corruption shapes)
differentiate `config repair` from the graph check: missing active or staged
descriptors gave 16 successes/no-ops; malformed `deleted` and malformed active
history gave 16 failures/no-ops. `config check` refused the damaged graph. The
immutable run index SHA-256 is
`31f344825a7a8ccbf423b8045e5f3ff83460e53976705e1408ad07f4d170a2a6`.
The `--commit --rollback` option pair is a native parse failure (exit 2);
`--fix-metadata` may be combined with either option. `--force` is not a repair
option.

## Actual interrupted first publication

Native workers on isolated copies were stopped immediately after observed
structure/data progress. The source staged databases' SHA-256 remained
unchanged. The frozen Russian File captures' index SHA-256 is
`929f27ee0c3930808fb7023de7b46c2101deaf47e1487ffe37e7319ec6327e39`.

| Build | Phase | Status | Tables | Config .new / ConfigSave physical parts | Captured file SHA-256 |
|---|---|---:|---:|---:|---|
| 8.3.27.2214 | structure | 100 | 70 | 2614 / 2614 | `feeee58643e513abd09908a953f3755755418467ee781ebf3ff89793e2ada0e1` |
| 8.3.27.2214 | data | 200 | 411 | 2614 / 2614 | `6552248e50550e25e97a4a4e1f9b61aecc6334c33736427033bb4fb5dbf5503a` |
| 8.5.1.1529 | structure | 100 | 70 | 4382 / 4382 | `5fd6de480de71017a1d467aea1954e4ab4d1ee60b41a9615b5a8e24174f3b318` |
| 8.5.1.1529 | data | 200 | 428 | 4382 / 4382 | `9b8198b7b2b373965177a8b8895ab2d12d0cc1da0e69ecc9106e6ea03e4a2c96` |

Every Config copy matches the corresponding ConfigSave part in name (plus
`.new`), DataSize, payload, flags, and creation/modified timestamps. The
original published DBSchema and SchemaStorage.CurrentSchema match exactly.
Both initial File physical catalogs match all 70 definitions of the retained
clean-room File create seed. The 85 early data image has all 358 planned NG
definitions' physical fields; one enumeration has only its first index, an
exact prefix of the two expected indexes. The later native acceptance capture
has both indexes on that relation, with every other pending definition
unchanged. The later interruption index SHA-256 is
`c2323bab247898b1a5ee06cce941f7da6644f4fbc49389df302475a842ea16a3`.

The native replay of the four captures in the six admitted mode combinations
(default, commit, rollback, fix-metadata, commit+fix, rollback+fix) completed
**24/24**. At Status 100 every mode is a byte-identical no-op. At Status 200
all modes delete exactly 341 or 358 pending relations, retain the entire older
catalog and all Config/ConfigSave/Params/Files physical parts, and change only
SchemaStorage status and its created-generation marker. Old schema bytes are
identical. Check succeeds and every repeated repair is a byte-identical no-op.
The immutable replay index SHA-256 is
`0761b884bfb9cf2e5b0b16ed88270502727cc2249d1dc2a8718882bc2c20672d`.
An independent reviewer rehashed all 24 postimage receipts and verified the
exact logical table/row differences.

Additional English 27 captures and replay have index SHA-256
`8aa0f819b9137759e29a399481a11de4230eef5bd2730ab1e1b12f04164f8612`.
Native check reads both interrupted states without modification; native
apply after repair produces the complete configuration, receipt SHA-256
`9901295df2983e7f79c89feb12f68b5a4d982ccb567b24bb4ba60f5b4fa915ce`.
Compact generated mixed Catalog/Document/EDS native structure interruptions
on both builds (12 exact stage copies) have index SHA-256
`e66b6ad91e7ca34a751f9441b5946b20e6d383edb619239d5aecf54da99e847b`.

### Candidate File continuation (development checkpoint)

In a development binary with SHA-256
`38c1d18aadf79dbbee9e6f0e7241c64d780d049829816b2beeb0483bdf32a015`,
with native discovery variables removed and an empty `PATH`, both the compact
structure interruption and the full combined Coverage data interruption on
each platform passed `check --force`, `repair`, `check --force`,
`apply --force --dynamic=disable`, `check --force`, `export`, and repeated
`apply --force --dynamic=disable`. All 28 command exits were zero. The two
structure repairs were byte-identical no-ops; the two data repairs changed
only their disposable copies. Both checks, export and repeated apply retained
the complete file hash, and the original frozen inputs retained their hashes.
Full export against the original independently proven combined fixture
(pin `5c77f42b`) matched 2,626/2,626 and 4,410/4,410 files, respectively,
excluding `ConfigDumpInfo.xml` from that comparison. The run index SHA-256 is
`246aa13610721eef5cd864c9e613970fda49428148f6e8e582834c27c899c686`.
This is a development smoke checkpoint, not the final sealed binary or the
six-mode raw postimage replay. Those remain explicit separate gates.

### Sealed candidate File repair matrix

The subsequent compact serial replay used the clean `iter` candidate built
from `26322258d0a63485b917dcc0957e77acccf45881` (embedded dirty flag false,
binary SHA-256 `ce34512ea55ce1dc4d1b2b4cb676d642be6a69bf8a3046dac2837f8877e9aa2d`).
With empty PATH and native discovery variables removed, all **24/24**
profile/phase/mode combinations passed `repair`, `check --force`, full
physical readback and repeated `repair`. Native mode postimages are the
immutable 24-case oracle above. Every decoded service row, complete table
definition (except physical allocation page ordinals), record and index
inventory matched its native postimage. All twelve structure repairs were
byte-identical no-ops and all twelve data repairs retained exactly 70 old
tables. Check and repeat retained the exact candidate file hashes, and every
frozen source remained unchanged.

The compact harness kept an independent lossless compressed physical JSON
postimage per case, all command logs, original and decompressed hashes and
an atomic case receipt. Temporary test copies were removed by their owned
lifetime, reducing retained evidence to approximately 212 MiB. An additional
audit decompressed and rehashed all 24 snapshots, compared every normalized
table/service value to the corresponding native snapshot, and rehashed the
four frozen source files. No test scratch remained. The complete run-index
SHA-256 is `d389ee2a0a3c0f2f65ab55fffc6cc0738b19cc425ad9ac6bae1259a67cd8c97e`.
This proves the sealed File repair modes for the measured first-publication
phases; the later interruption states, full final-integrated continuation
matrix and unsupported scopes are not implied by it.

## Native PostgreSQL controls

The native compact 27/85 matrix has 32 cases per build; receipt SHA-256
`62f98c7acbaf26c4bbdb74823031a9e049f794ae5cb066fed7d167c482f24879`.
Both real structure and later acceptance interruptions left the same prepared
configuration plus verified preliminary service records. Status 200 has
three empty typed pending relations. All four repair modes remove precisely
these relations and reset the generation markers without changing old schema,
configuration or other service rows. Status 100, healthy and missing-descriptor
cases are no-ops; malformed deleted/history cases are refusals. Candidate
SQL executor and populated pending generation tests remain separate.
