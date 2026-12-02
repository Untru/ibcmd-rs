# Initial Catalog and Document members — #817

The first-configuration planner now builds own attributes, tabular sections
and section attributes through the existing checked create models. Registry
classes are bound at their first record, in root/member preorder. Physical
tables, complete DBNames allocations, nested type registrations and XDTO
properties belong to the same portable plan. Existing incremental registry
operations retain their lookup-only contract.

## Failing-first cases

The permanent generated first-attribute test initially failed with
`registry has no class`. After first-use class binding it reached the
previous nested-generation refusal. The implemented member planner makes
the test pass on both selected profiles. A second permanent test reproduced
the hardcoded line-number precision: the generated section requested nine
digits, while its schema used five. Its complete field and XDTO assertions
now pass for every supported precision, on both profiles.

`LineNumberLength` is an owned, bounded value rather than an adapter slot
guess. Existing tabular-envelope schemas distinguish legacy default five
from explicit precision; malformed modern envelopes cannot retry a legacy
default. The same typed value drives schema precision and XDTO maximum.
All four declared wrapper roles have positive and rejection tests. The
documented platform domain is five through nine, introduced in 8.3.27.
[Official platform description](https://wonderland.v8.1c.ru/blog/uvelichenie-kolichestva-zapisey-v-tablichnykh-chastyakh/).

## Retained native measurements

No new platform process was started. The native inputs were read-only,
previously retained synthetic configurations, with hashes recorded in
`task6b-component-manifest.json` in the private lab.

| Reference | Exact comparison | Result and boundary |
|---|---|---|
| Native 8.3.27 populated File reference | Complete DBNames; all sixteen decompressed SI bodies byte-for-byte; both complete metadata schema entries, including Catalog attributes and its tabular section | All equal; DBNames contains 63 entries and maximum 65 |
| Native PostgreSQL 8.3.27 reference | Complete metadata schema entry for each of two catalogs with an own attribute | Both equal |
| Native PostgreSQL 8.5.1 reference | Complete metadata schema entry for each of two catalogs with an own attribute | Both equal |

The File measurement plans from the independently retained native-create
protocol DBNames plus an empty metadata schema. It does **not** manufacture
an empty native snapshot by stripping final schema. No authentic same-File
before-first-apply snapshot was retained, so this is not a complete File
core-schema or executor-cycle proof. The retained PostgreSQL references
also have owned catalog forms: full bootstrap still refuses those
unimplemented bundles. Per-object schema equality is not full 8.5 SI
parity. No authentic native 8.5 section or Document-member reference was
available for this component; generated tests and existing model evidence
do not replace those missing measurements.

The input File SHA-256 still matches its original native manifest:
`2825018be34981bfae2c1bbdeae490b5c59babc90991bfa270d4b734e0595f6f`.
The measurement source, native-row snapshots, commands, complete SI hashes,
comparison logs and source/receipt hashes remain in the private lab. No
native tree, database, application payload or raw cache is committed.

## Permanent coverage and checks

Generated sources exercise both profiles with own and section attributes,
all five supported line precisions, builtin/composite type patterns,
references among admitted Catalog/Document families, multiple objects in
one batch and a managed common form. Tests compare registry preorder,
first-use classes, complete allocation counts and physical indexes. Invalid
precision, duplicated member identity and unresolved references fail before
a plan is returned.

The explicit `Index` case for a DocumentRef in a document section uses the
existing generic declared-index builder. Its complete logical and physical
index definitions are asserted; `DontIndex`, missing and other values keep
the conservative refusal. The underlying declared-index convention is
documented in [new-object rules](../../../../docs/apply/new-object.md).
The native automatic-index decision for these references remains open.

Checks run with the pinned project toolchain:

```text
cargo test --locked -p ibcmd-restructure -p ibcmd-metadata-model -p ibcmd-restructure-engine
cargo test --locked -p ibcmd-config-apply
cargo clippy --locked -p ibcmd-restructure -p ibcmd-metadata-model -p ibcmd-restructure-engine -p ibcmd-config-apply --all-targets -- -D warnings
cargo fmt --all -- --check
pwsh -NoProfile -File tools/validate-physical-adapter-policy.ps1
npx --yes @fission-ai/openspec@1.6.0 validate replace-native-configuration-operations --strict --no-interactive
```

The affected packages pass 354 tests, including the previous 24 common-form
tests and framing/root-asset checks. The apply package passes 282 tests;
six environment-dependent tests retain their existing ignored status.
All-target clippy, formatting, the staged policy guard and pinned strict
OpenSpec validation pass. The policy baseline preserves every historical
record, adding only one reviewed empty schema-owner file and three reviewed
occurrences for existing field/index/XML rules. Parent integration owns the
full required CI and fresh independent review.

Task 6b and #817 remain open for the other metadata families, owned assets,
unmeasured indexing cases and the complete native-free backend cycles.
