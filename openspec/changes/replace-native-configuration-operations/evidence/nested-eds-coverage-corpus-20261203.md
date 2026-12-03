# Nested EDS generated corpus and strict import normalization

Public fixture [PR 12](https://github.com/Untru/1c-fixtures/pull/12), pinned
commit `bb31bffce5a7c9f1cf3f296b529f96ebf640c6bf`, adds 11 generated variants
plus the seed configuration on 8.3.27.2214 and 8.5.1.1529 (29 visible native
files per compact set). Table/record/object data, zero and multiple keys,
primitive/composite/binary/UUID fields, cube resources/dimensions and OLAP
parameters have independent two-round native proofs. The original XML
recipes are retained, not rewritten to the oracle's post-import defaults.

All standard and derived combined manifests are rebuilt. The 27 native-85
storage rebuild through the previous 8.5.1.1150 producer retains all 930
prior managed-form bodies. Native 1529 regeneration independently exposed
1,748 changed hidden form bodies despite the old visible XML being identical.
The final 1529 seed preserves the previously native-proven raw form bodies
and adds the independently native-generated EDS entries. Native load/export/
save/load/export confirms the complete independent XML tree; an independent
complete body extraction confirms 1,794/1,794 old forms unchanged. Both
stored command-panel sets likewise retain 930/930 and 1,794/1,794 former
actual raw bodies, with the native XML normalization control. No previous
visible file or variant is lost.

Fixture `tools/verify_corpus.py` passes (41,318 files, 264 native-proven
sets); all 47 generator tests pass; fixture CI succeeds on Windows, Ubuntu,
and macOS.

## Failing-first original XML import

The prior sealed `7df5204d1453f1bebde31233630c31ba4a9e444b` candidate refused
the original generated source on both profiles, preserving the entire File
database hash. On 27, two of 29 files disagreed: native import canonicalizes
ObjectData with zero or several distinct keys to NonobjectData. On 85,
those two and three missing unused `pal` namespace declarations differed.
Retained index SHA256:
`b2ee4a2a6f3a128618c66e2a1106f10c258b4fc5d1e2d83a839c482f91b31f1a`.
Additional typed-field controls required native undefined FillValue for
the measured explicitly empty string value on direct nonstring types.

The importer and its strict stage verification now share the same narrowly
scoped native normalization (external-source descriptor owner path, metadata
namespace, version, declared typed property and key references). Only the
expected source is canonicalized; the actual output is never rewritten.
Source bytes are rebound to the hashed census before normalization. Negative
unit tests reject foreign scope, malformed cardinality, unmeasured type,
nonempty fill and other altered properties. Targeted tests: 4 XML normalization
tests, 18 metadata-model external-source tests and all 34 stage-guard tests pass.

## Offline corpus acceptance

`cargo test --locked -p ibcmd-rs --test integration coverage_corpus:: --no-default-features -- --nocapture`:
64 passed, 0 failed/ignored. Log SHA256
`89f5d91ea4bce11a11bd83af86e61258266795b4803f2819013997046e09f3f2`.

| Profile/set | Equal / native-proven variants |
| --- | ---: |
| 27 compact nested EDS | 13/13 |
| 85 compact nested EDS | 13/13 |
| 27 ordinary combined | 1088/1088 |
| 27 native85-storage and stored-panels | 1087/1088 each |
| 85 ordinary combined and stored-panels | 1521/1521 each |

The two 27 derived sets retain their previous known `Configuration.xml`
non-emission; `configuration` was not in their prior baselines. There is no
new regression. `tools/coverage/update_baseline.py` adds 274 independently
equal assertions across 17 sets; an independent old/new JSON set comparison
confirms all 13,686 prior baseline assertions are retained and each addition
names a native-proven variant. Baseline remains in the consumer repository.

This is offline codec/corpus evidence, not completion of the actual original
XML import/first apply on three live backends or existing nested EDS changes.
Those are separate lifecycle controls.
