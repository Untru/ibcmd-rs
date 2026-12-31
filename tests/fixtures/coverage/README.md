# Converter coverage baselines

Native inputs and oracle artifacts live in the pinned public submodule
[`../1c-fixtures`](../1c-fixtures), repository https://github.com/Untru/1c-fixtures.

This directory retains `baseline.json` and `storage-baseline.json` at the same
platform/set paths. They are converter promises and are not owned by the corpus.
Do not remove an equal variant or path to accommodate a corpus update.

```text
git submodule update --init --recursive
python tools/coverage/fixture_paths.py
cargo test --locked -p ibcmd-rs --test integration coverage_corpus:: --no-default-features
```

Source probe refusal and native parity expectations remain in
`../coverage-records/source-probe-expectations.json`, keyed by stable probe ID.

## Stage 1 export baselines (#1646)

For [fixtures 013a6f95](https://github.com/Untru/1c-fixtures/tree/013a6f953fc674483b0e4a6a40cc2a863ca383e9/coverage/8.3.27.2214),
converter `dc6680fe1` exported the platform CF of each set below on
8.3.27.2214. The comparison against `native/` was byte-for-byte. Each
combined tree matched all 2,707 files. Counts below include control cases
and shared configuration entries. The combined sets repeat class variants.

| Set | Added equal entries | Rule |
| --- | ---: | --- |
| `corpus-orphan-values` | 11 | E1, absent types and missing or foreign values |
| `corpus-subsystem-references` | 3 | E7, unresolved subsystem members |
| `corpus-common-attribute-content` | 8 | XML control, import drops unresolved members |
| `corpus-stored-common-attribute-content` | 4 | E8, an unresolved member survives in storage and is omitted on export |
| `corpus-mxl-font-default-scale` | 5 | E9, default and explicit font scales |
| `corpus-form-facets` | 21 | E10–E14, events, Gantt settings, command exclusions, choice arrays and tooltip order |
| `combined`, `combined-native85-storage`, `combined-stored-command-panels` | 48 each | Combined XML variants, excluding the E8 storage overlay |

`CovFacetCommandTwoActions` already has one action in the CF and native
XML. Its export entry cannot demonstrate how import handles two actions
in one slot (I15). The platform-refused `CovFacetTableExcludesDeselectAll`
stays outside the baseline.
