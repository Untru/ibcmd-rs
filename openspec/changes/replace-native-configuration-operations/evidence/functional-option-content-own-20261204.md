# Retained FunctionalOption Content: own-only File and PostgreSQL, 2026-12-04

Candidate `c7ff7739d47818a38713f54fa120f1973eaf33b6`, dirty=false, fixture pin
`0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`, SHA-256
`30fd5157c2f2804e127b5dcbd19508537ff91e521e9a8418c6cab765a44fb9f3`.
Built from the clean integrated 6a180 revision plus the compact control and
complete retained FunctionalOption writer dispatch, with pinned Rust 1.95.
All source imports, exports, applies and creations used only `ibcmd-rs` with
empty PATH; frozen historical controls were read-only. All bases were disposable
and located in the lab. No typical/application configuration was used.

## RED and correction

Prior candidate `6a180047465f4ef2cfa6854b5aa75520618dbb99` refused the two
valid Content edits before staging on both profiles. Base-free `cf bootstrap`
and `cf export` did reproduce the changed descriptor exactly; the retained
compiler had selected the legacy header-only writer, retaining old Content.
The correction selects the full owned FunctionalOption descriptor writer
only after reconstructing the complete previous descriptor AST. The ordinary
exact produced-source readback and independent apply cache proofs remain
required. A permanent both-profile File integration test passed.
The failed receipt is retained (`own-functional-option-file-357d5265ea3046d2a591ede800169b04`,
manifest SHA-256 `6a7462b0b19b8bb4ee5e0eafa6710505acc77a92156981b602b96e05384a0777`).

## Compact own File source roundtrips

`tools/own-functional-option-file.py`: 10/10 cases, 8.3.27.2214 and
8.5.1.1529. The generated source has five XML files (Language, root, Catalog,
Boolean Constant and FunctionalOption); each database is 3,629,056 bytes.
Initial own-create/import/apply/export, canonical and legacy root aliases,
wrong alias refusal preserving the full image, Content reference addition,
full source equality, complete physical schema/application rows and DBNames
preservation, exact inverse cache and no-stage repeat all passed. The exact
Content inverse restores the complete original XML and inverse-cache plaintext.
Manifest `own-functional-option-file-c233a797920644c0803c928dd32b88d3`,
SHA-256 `aa2f3930f4ee6995968f8a4d024d1c4827327069ab14bf732601346a289a4a1d`.

## Compact mixed CommonForm File controls

`tools/native-common-form-lifecycle.py --mode composition`, retained own
body/flags/removal 6/6 across both profiles. Each retained publication
preserved complete physical schema/application values, exact DBNames,
correct full XML, and the expected complete inverse cache; inverse and
repeat passed. Removal without removing remaining references was refused
before staging, preserving the full input image on both profiles.
The frozen input and historical reference hashes remained unchanged.
The frozen application/staged images are about 4.21 MiB per profile.

The first comparison failed at the read-only service reader's unmeasured
`en_US` index verification (old reader SHA-256 `f4379ece166d8247d779a96483122c6a7b37252c259c444cf2c55e350ce30df9`).
Relinked the identical read-only reader source (SHA-256
`7200a0e1c8f607c3ba12c855cdc2824dd79658e220cbbce292af810fd575e601`)
against the candidate's FileDb library, with new reader SHA-256
`876fc2f2306bbdef08eb51308321377094a6107a45463f0ed432bfea6be31edf`.
No comparator or index verification was relaxed. The old failed comparison
is preserved (`own-existing-common-form-a6163216139b4b1f92df6b1f4aec1283`,
manifest SHA-256 `836bb91cbb946e03bb3afec76ca8b2ab8dac1cc3d2dfb821fdb7acd1e7a42344`).

The rerun's retained own lifecycle is entirely green; its independent
historical initial-stage comparison remains strictly non-identical. In both
profiles the full XML, complete logical table definitions, logical DBNames
and measured caches match. The only logical nonservice row/key difference
is `_Node53`: one current-node row and four verified keys in each image,
with only `_IDRREF` (independently generated runtime node identity) and
`_LASTUPDATE` (execution clock) differing. All other row cells match. The
raw and logical historical initial score remains false, and the aggregate
script exits 1; this is not represented as a new native parity success.
Manifest `own-existing-common-form-b02e37236afb4b23857ccd7a5cba712e`,
SHA-256 `afa0ec9a4a3117463a27c41dcb9665621df1624716d5e2e380ac235bd2a20c34`.

## Compact PostgreSQL CommonForm + FunctionalOption removal

`tools/own-retained-registry-sql.py --matrix common-forms --case
common-form-composition-remove --backend postgres`: **2/2 passed**, 27 and
1529. Created own disposable databases from the generated frozen source;
completed owned baseline create/import/apply/export, simultaneous Form and
FunctionalOption Content removal, exact full authored XML and inverse
visibility map, complete held physical catalog/application data and DBNames
preservation, no-stage repeat, inverse import/apply/export and exact previous
cache plaintext/registry. All active/staged extension and security census
guards held, both stages drained. Both databases were dropped after exact
cluster/DB custody and no-active-client checks; absence verified. The
immutable comparison receipts and frozen reference inputs remain present.
Manifest `own-retained-registry-sql-a1bf8216c7a242fdba15f8a0ad9f9597`,
SHA-256 `585048bcb945aab12393cb6d8a5f27a964cbb35fd8fae88ab8abaf7d3a38480d`.

## MSSQL retained removal RED and cache-epoch correction

The same sealed candidate ran the two exact MSSQL profile controls. Both
own creation, baseline import/apply/export, authored Form removal/option
reference import and complete stage census succeeded. Apply refused before
mutation with `plan existing Help service publication: unclassified or
duplicate typed cache update`. Both complete staged SQL preimages were
unchanged; both disposable databases were dropped, absence verified.
Manifest `own-retained-registry-sql-aca1673762164ea79ec949589506e306`,
SHA-256 `3e6845d2d68d86b4d546558b780d4c85b84a8c9e7ed2a5eab979af0db71ece37`.

Correction `948a2caedfcf5f6844478c9c092bd5572bc2bc84` adds exactly the
schema-owned FunctionalOption inverse-cache identity to the MSSQL typed
epoch-composition whitelist. Cache derivation, old-row binding, duplicate
and conflicting prior-rewrite rejection remain unchanged. The permanent
cache epoch composition regression passes, including the bound CF8 payload
and duplicate/unknown refusals.

The integrated sealed candidate `baf5456f424b794d3b8efadbfc28864b6447a1a2`
(SHA-256 `76c46c8c8c02a56c3a4a8972bedc8b3a8016c9c1a99982f01d78a1252eec0b62`,
clean build, empty platform PATH) reran the same two MSSQL composition
removals. Both profile cases passed own baseline import/apply/export,
combined option reference and Form removal, exact active source/registry/cache
and full physical catalog/application preservation, no-stage repeat, inverse
import/apply/export and exact prior logical state. Both disposable F-owned
databases were dropped after custody verification; absence was verified.
The immutable manifest is `own-retained-registry-sql-91bdc68b07464c9c96e33e7932338f8f`,
SHA-256 `8a75263d54884d170da428e22df2e481ca7f4ab710f4d2ec239f52c369c796fa`;
`complete=true`, both case `success=true`, zero native invocations.

This completes the scoped retained Content/combined CommonForm removal
own-only matrix on File/PostgreSQL/MSSQL and both profiles. Membership/Location
and other properties remain separate proofs and tasks. No newly measured
native same-stage SQL parity is claimed.
