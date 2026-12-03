# Mixed physical-owner TypeIndex phase

The two mixed clean-room HelpProps controls from
[physical declared-type dependencies](initial-physical-help-dependencies-20261203.md)
introduce Report and DataProcessor tabular-section classes, Sequence and
InformationRegister. Their complete TypeIndex dumps on both profiles differ
from the previous matching class history at the ninth-key hash-table growth.
All 218 earlier native class inventories still match that history.

The read-only audit extends the earlier sealed 218-control receipt with the
two exact native twelve-class inventories. It enumerates 4,060 distinct
single contiguous-block relocations, retaining four that match all 220
native inventories. Of those, two preserve the existing synthetic mixed
planner regression as well. The nearest jointly matching history (eight
pair inversions) moves the adjacent InformationRegister/DocumentJournal
block after DataProcessor.TabularSection, before AccumulationRegister. The
nearest unconstrained native-only history (five inversions) changes the
existing synthetic regression and was not selected. The synthetic regression
is a compatibility constraint, not an additional native measurement.

The new schema-owned history applies globally; no class-presence shortcut,
metadata-name exception, generated-type entry rewrite or HelpProps change.
The original 218 inventories and existing synthetic mixed planner test
remain unchanged. A test adds both new native observations and directly
plans the independently generated mixed control on both platforms.

Audit receipt `type-index-matching-history-220-preserving-controls-20261203.json`
SHA-256 `3d882d4624589ead18ed979a30078de909b02c9b52010f7952f7ad08c92dfd41`;
audit script `refine-type-index-physical-help-20261203.py` SHA-256
`b5023b9cf35fca591bd1e6db0c26be2b98eb29a5ae04f35f2c6eb6ea6596fd9c`.
All 220 reported native class inventories are exact. Candidate
`e423ef9bae5355faf6df1e911bca21d80627a5e6`, test-only parent
`b4beee7b26ab9858f98ed888c139f8ba416b05dc`.

## Whole-plan read-only replay

The current source was rebuilt and linked using Cargo's exact
compiler-artifact paths. Helper `physical-help-220-e423ef9b-replay214.exe`
SHA-256 `3093847958ac4a258dcdf9d0b2b9542b8618361a674169568d4989609d9ddb02`
replayed the original input index (SHA-256
`276c03dc2675312af42f0f19f5af5d36281a0d84704afae5a035b32fa28b16a5`).
All **214/214** previously captured small cases match original native DBNames
and its publication transition, DBSchema, all 16 SI and CONFIG promotion.
All stage and applied database hashes match the original manifests and
remain unchanged. The report `physical-help-220-e423ef9b-replay214.json`
has the same SHA-256 as the previous exact HelpProps replay,
`60a41c4136b250bb721a346e963c4caba0dfe03827f0519a964a232d7d77769b`.

Helper `physical-help-220-e423ef9b-full.exe` SHA-256
`f8e5610153195cbd65c03918f4c7bc7d2d302a5afb2a6bb2916e69d452b3a8ff`
compares DBNames, DBSchema, all 16 SI, physical table inventory and CONFIG
transitions on the historical complete Coverage four cases, current pinned
revision `5c77f42` four cases and the two mixed controls. **10/10** entire
plans match byte-for-byte within the measured scope, including TypeIndex.
All 20 input snapshots match their independently recorded manifest hashes
before and after replay. The aggregate receipt
`physical-help-220-e423ef9b-full/aggregate.json` SHA-256
`e4a460ec8c25cf2a3a626a22ebd515566c3a2e1cd64aeacfb7cd4558cd1153b3`
records exact case and helper hashes. All eight complete Coverage result
receipts retain their previous byte-exact digests. The new mixed 27 and 85
receipts are identical, SHA-256
`8b6f697947fad75788671e371c3cc96165d3f2d98362be935d718b66724aff67`.
This is a measured planner result; actual autonomous three-backend
publication and subsequent updates remain separate acceptance work.

## Verification

- `cargo test --locked -p ibcmd-restructure-engine --test bootstrap cache_phases::`
  failed at the two new assertions before production change; RED log SHA-256
  `e05d2e41dac691b9e229bd4d1dc9f727d0d28ba08e5fd9e38f346a9e8bb9aa1f`.
- `cargo test --locked -p ibcmd-restructure-engine --test bootstrap`:
  185 passed, zero failed; including the unchanged mixed planner regression.
- `cargo test --locked -p ibcmd-restructure-engine --lib`:
  188 passed, zero failed, one existing ignored.
- `cargo clippy --locked -p ibcmd-schema -p ibcmd-restructure -p ibcmd-restructure-engine --all-targets -- -D warnings`:
  passed; `cargo fmt --all --check`, unchanged physical-adapter policy guard
  passed.
