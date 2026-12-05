# Geographical schema field: strict initial publication (#817)

## Native control

The pinned public 1c-fixtures commit
`5c77f42be7cf67ea5dace3d57ed7fff27e42cf00` already provides the
8.5.1.1529 combined Coverage managed form
`CommonForms/CovHybridGeographicalSchema/Ext/Form.xml` (SHA-256
`229fc3fb3cb0131e5b0a402b2069763b3babbc049a2f21ea580c7e96155ef911`).
There is no corresponding object in the 8.3.27.2214 fixture; it is not
necessary to create another native test configuration or add a raw body
fixture. The previous frozen independent native first-publication
snapshots provide both English- and Russian-process controls:

| Locale | Native staged snapshot SHA-256 | Native applied snapshot SHA-256 |
| --- | --- | --- |
| English | `15fe1f150ad2e70588439f196812fcfd9c1db14c00729f475065c17be32c4deb` | `fd99035a574226849270a55d75bea2850da269ed8abd693ee8fd35b9a42ad17d` |
| Russian | `a84b2f6eb71f0244c779a38d4fc00f4f4cd9e385c65f5c7ad0e5b5af4967624a` | `dd6a84b57a0700e17169eeead13fe54a4f96fc112a760aaf21940cf60c4afdf1` |

Read-only inflation and hashing of the owner-bound form row in both
`CONFIGSAVE` and `CONFIG` yielded the same 2,405-byte plaintext SHA-256
`163511d363472b6a1d216e8331015a07c02ad6076a34a924cf729e29e7414c67`
in all four stage/postimage combinations.

The native option bag is exactly
`{2,50,10,1,1,0,{0,1,0},{4,4,{0},4},1,0,0,1,0}` (ignoring
physical tuple formatting). 8.5 down-conversion already turns its colour
envelope into the classic-view tuple `{3,4,{0}}`; the strict validator
was comparing this converted view against the original modern default.
It now admits those same measured default options before and after the
existing primitive converter, preserving rejection of an unknown or
altered option. No body is rewritten, no metadata object's name is used
as an admission rule, and the original native staged bytes are retained.

The native-body test independently reconstructs the exact staged public
body from its XML using the existing writer and three measured, unrelated
wire-default corrections **in test data only**: the native embedded menu
and tooltip use anonymous `{0}` identity tuples instead of the explicit
XML-generated IDs, and the empty auto-generated actions panel has the
English suffix instead of the current writer's Russian suffix. The
original generated body has SHA-256
`605d457676da70e79a50f78fb9786de7a63bdd54883e7e6bb1affd32a7235530`;
the reconstructed body is pinned by the independent native SHA above,
not an expectation derived from the fix. Both variants must plan
unchanged, preserve schema, names and all `.si` cache rows from the
bodyless baseline, and export the complete native geographical field
subtree, including context menu and tooltip identities and omitted
default geometry, line-for-line after trimming indentation. A modified
unclassified field option is refused.

Those three sparse-writer representation differences are **not**
claimed repaired by this admission correction. For this measured form,
both wire forms export the same field XML; wider sparse-service identity
and generated-panel locale behavior remain separate from this change.

## Test-first verification

The permanent test at `4460638782a83c04186190054f8d524970fbd0b5`
first failed against base `da862423f79980cd349efccb7419e05233a0be92`:

* `cargo test --locked -p ibcmd-restructure-engine --test bootstrap geographical_schema_field_preserves_the_native_managed_form_bundle -- --nocapture`:
  failed at `native geographical field must be admitted: ... geographical field options are not yet classified`.
  RED log SHA-256 `c513e1d11b1d32c4182b23ffea1e25b94c73e65479e77126178598f349022d70`.
* The same focused test on
  `e9094cecabc572675ce389f168890488cdd732fd` passes, including
  SHA-pinned exact native staged-body reconstruction and both exporter
  controls. GREEN log SHA-256
  `03d83302f6736366bacb96df4a2c6dbf084ad0097c9592364566e9440edc3c0d`.
* `cargo test --locked -p ibcmd-restructure-engine --test bootstrap -- --test-threads=4`:
  169/169 PASS. Log SHA-256
  `23626fa065dd81dc35847c9142be21972237caca253627482c4f38d5d202b4ef`.
  Exact sealed test executable SHA-256
  `6634e6c8a130056538dde7f4c09fed88df730e09d7fb2cbaa1a14df4704153f7`.
* `cargo test --locked -p ibcmd-form-body --lib layout_8_5_1:: -- --test-threads=4`:
  12/12 PASS. Log SHA-256
  `6bb083251a02d2e1de35c77413623c987fee0c4696ed843a146ccf653931602a`.
* `cargo clippy --locked -p ibcmd-form-body -p ibcmd-restructure-engine --all-targets -- -D warnings`:
  PASS. Log SHA-256
  `34c0370e88e0dc3138ce694374018c38e031c0b32c36db8bead99dc15d243de8`.
* The unchanged physical-adapter policy guard passes; no baseline changes.

This component proof does not claim completion of #817 or a full
backend-specific apply, and the integrated PR's required checks and
complete frozen-stage replay still apply.
