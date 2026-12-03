# Retained Style body admission

This increment fixes the existing ordinary-publication copy handler: the
metadata checker already recognizes the declared Style body, but the
portable payload gate previously failed with
`copy body has no typed source-asset route`. The existing Template
selected-input guard now also binds the Style family. The engine resolves
the root UUID and actual Style/StyleItem membership, verifies the complete
unchanged descriptor cohort by typed reconstruction, and validates both
old and new complete packed bodies against the closed item-kind graph.
Changed payloads require distinct non-nil versions. The SQL selected
input guard includes exact body parts and absent staged bodies, and
continues to refuse unmeasured mixed structural or dynamic publication.
An unchanged packed body with the identical owner binding is retained
without an unsupported-codec classification. No new physical schema,
service-cache, runtime delegate or dependency is introduced.

## Independent native controls

The source manifests of each of the two selected independent applied
images per profile have 44 files. Exactly 43/44 paths and SHA-256 values
are equal; the only differing path is
`Styles/CovErpParityStyle/Ext/Style.xml` (auto-font vs other-font).
The root and StyleItem identities and the Style/StyleItem stored descriptor
ASTs are equal. The read-only transition validator checks the actual old
and new native packed Style bodies on 8.3.27.2214 and 8.5.1.1529. Both
controls have 17/17 exact Params payloads (16 SI and DBNames), identical
DBSCHEMA and SCHEMASTORAGE payloads, and 75/75 equal table definitions.
Both have empty CONFIGSAVE in their applied snapshots.

The independent first applications do **not** have completely identical
raw Config, Files, or Params snapshots. For each pair 38/43 Config logical
streams match; besides the changed Style body the versions stream,
generated Configuration tail scalar, and two compiled CommonModule
streams differ. Independent clocks and runtime-derived Params/Files
records also differ. This controls the semantics of a body-only source
change, not independent generation identities or the exact lifecycle of
an existing live database. No measurement asserts those generated
differences should be copied, forged or normalized.

The retained relative directories below the autonomy lab root, manifest
and applied snapshot SHA-256 values are:

| Profile / source | Directory suffix | Native manifest | Applied rows |
|---|---|---|---|
| 27 auto-font | `initial-style-additional-values-0dc5be67d6/8.3.27.2214/auto-font` | `c2be815f3c1b90a8c237ce7ce4459d606b2534967193ae87726d633db5663d2a` | `ccf4d903c58baf608eec36bf0028216778763134a35dac8dadeaff0b66f6d816` |
| 27 other-font | `initial-style-additional-values-245eb016f7/8.3.27.2214/other-font` | `f642985a27b7925f080fd207bda68b16198095b2bf45327c6a2def4e50e6028c` | `7dba4e046460f8530b8cad84992e7c5261d943ff0b60d0b266291ae8c1b665c8` |
| 85 auto-font | `initial-style-additional-values-6696d982b8/8.5.1.1529/auto-font` | `0c5c813911b42f30501c1aba56f7d3c476ee6527aeba315783c765e274b00344` | `7f38532f7d3621b6a94956288a28770abf153df875962d5733999d2d2995e455` |
| 85 other-font | `initial-style-additional-values-b9fec9fa16/8.5.1.1529/other-font` | `05da6be3acad857b00a1624fbf3e857fd83a18e2a5534143a50e151eeee257` | `96c0368ad190ea9f1dd55ff17e9ceaa4e72ae75c6da03c2924d53080468076f8` |

## Verification

- The new generated public-fixture test failed before the code change
  with the precise missing route named above. It passes after the fix on
  both profiles. Incorrect owner/suffix, unbound and wrong-kind item
  references, altered declared cohort, stale body versions, malformed
  old/new frames including trailing data, multipart gaps, missing staged
  data, history and nonordinary publication remain refusals.
- An unchanged opaque Style body and an unchanged previously unclassified
  HTML Template body remain legal retained payloads with exact owner
  identity. A changed unclassified HTML body remains refused.
- `cargo test --locked -p ibcmd-config-apply --lib portable::check::`:
  9 passed, one ignored native receipt replay.
- `cargo test --locked -p ibcmd-config-apply --lib portable::check::style_tests::frozen_native_style_cohorts -- --ignored --nocapture`:
  one test passed, two native pairs. Set
  `IBCMD_EXISTING_STYLE_RECEIPTS` to the four `applied-rows.json` files
  above in order, using the host path-list separator. The test only reads
  their snapshots.
- Entire config-apply library: 335 passed, 15 separately opt-in native
  receipts ignored. Engine bootstrap integration: 202 passed, engine
  bootstrap-filtered library: 5 passed.
- Clippy with all targets and `-D warnings` for both changed crates,
  workspace formatting and the physical-adapter policy all passed. The
  policy baseline gains exactly one new empty-occurrence file record.
  All existing records are unchanged.
- Implementation: `a801a38b8e7e6a05709fde33f5ca593f35862676`.

## Own CLI File stage/apply/export control

`cargo test --locked -p ibcmd-rs --no-default-features --test integration file_infobase::existing_file_style_change_roundtrips_on_both_exact_profiles_without_platform_tools -- --nocapture`:
one integration test passed, covering both exact profiles.

The test creates a disposable File infobase from the public empty
scaffold, two public Style descriptors and one StyleItem descriptor.
The independently generated 10-color canonical public Style body is
loaded and exported before editing one RGB value (`#111111` to
`#121212`). The changed raw body must have exactly the corresponding
decimal scalar replacement (`1118481` to `1184274`). The complete
staged row is promoted byte-for-byte with its stored headers, and every
other Config row remains exact or is promoted from its exact staged
preimage with unchanged payload. The only allowed other payload
change is the strictly recognized unsigned Configuration generator
footer; its entire prefix must remain equal. The deleted list is
empty. All sixteen SI row payloads, DBNames and unrelated Params,
all physical table definitions and all non-service table data remain
exact. The complete canonical export tree differs only by the intended
Style body and ConfigDumpInfo generation metadata. A direct test-only
injected trailing byte in the changed compressed stage is refused by
the Style checker without modifying the damaged source DB or its
backup. Restoring the valid stage, publishing and repeating apply
preserve the expected backup and the final image. All commands run
with platform-discovery environment variables removed and an empty
PATH. The test uses ordinary temporary scratch removed on drop.

This is a narrow retained typed-resource File executor and selected
SQL input guard proof. A same-stage native existing-apply oracle,
live SQL execution and broader mixed structural/dynamic/repair
capability still need actual platform/backend observations. The frozen
native receipts above predate this increment; no new native runtime,
typical infobase or lab caches were created.
