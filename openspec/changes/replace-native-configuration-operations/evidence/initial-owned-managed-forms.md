# Initial owned managed forms — #817

Catalog and Document forms now participate in first-configuration planning.
The planner reads the direct, schema-owned Forms collection, binds each
separately stored descriptor to one owner and resolves the owner's form
references through the existing name index. It checks complete versioned
form/header/purpose framing, typed properties and managed-form bundles,
including their module framing, before returning a publication plan.
The payloads are retained unchanged through the existing asset route.

Registry records keep owner/member/form preorder and first-use class
bindings. A consumed-form token permits the existing physical builder to
account for precisely those child collections whose descriptors and bodies
have been checked. Ordinary incremental create keeps its previous refusal;
there is no unconditional removal of unknown collections.

## Failing-first and shared parser dependency

The generated/public-source regression initially failed at the Catalog's
`DefaultListForm` reference because the separate child descriptor had no
bound name. It now passes for both profiles, including attributes and
tabular sections around the forms.

Separate lexical regressions showed that missing separators between
structured fields and doubled commas were accepted by the old tolerant
reader: eight owner/form/profile combinations reproduced the defect.
Bootstrap now uses the reviewed shared `parse_row_strict` API before
interpreting those rows. The same permanent cases, empty fields, trailing
tokens/records and valid native/source rows pass their expected outcomes.
The exporter retains its existing tolerant API.

The dependency is only the exact shared brace owner from parent commit
`3775a4b5e`; its Git blob is
`48eb6eb71c53d6dd0bb94b905990978ce2722c40`. The capability commit does not
duplicate that already integrated dependency.

## Independent native measurements

Native Windows 8.3.27.2214 and 8.5.1.1150 built disposable, synthetic
configurations in separate research runs. The sources derive from tracked
public configuration/object/form templates, with deterministic generated
form identities. Each has a Catalog and a Document with blank,
single-main-object and dynamic-list managed forms. Native create, import
and apply snapshots were retained; this is a real before-first-apply File
schema, rather than a final schema with entries removed.

Native tools were used only as the independent oracle. Candidate replay
calls the portable Rust planner directly on immutable snapshots and never
launches a platform process. Binary versions/hashes, exact sources,
snapshots, full original cache bytes and every comparison hash remain in
the private lab's `owned-forms-component-manifest.json` and referenced
receipts. No native payload, tree or database is committed.

| Reference replay | Complete DBNames | Full DBSchema | All 16 SI bodies |
|---|---|---|---|
| Native 27 first apply without owner form references | Equal | Equal | Byte-identical |
| Native 27 first apply with default-list references | Equal | Equal | Byte-identical |
| Native 85 first apply with default-list references | Equal | Equal | Byte-identical |
| Other admitted role/priority/help states, 27 | Equal | Equal | Byte-identical |
| Other role/priority/help states, 85 | Equal | Equal | Byte-identical |

In total, **22 native 27 states and 22 native 85 states pass** these complete
comparisons. One additional native 27 collision snapshot is explicitly
refused by the existing generic service reader: its `versions` declares 16
while storing 16 file pairs plus the generation header; the other 22 native
27 snapshots declare 17 for the same number of files. Its decoded SHA-256 is
`7b9cee1f07dd566be962e926570f8c001d61d3112ca9d31cd0adbd7023ca2875`.
It is retained as an anomaly for separate service-grammar investigation;
this component neither changes that reader nor normalizes the artifact.
[Native readback](versions-count-native-readback.md) confirms that its low
counter silently omits the last exported catalog's CDI version, so the
refusal preserves complete inventory rather than excluding a safe dialect.

## Checked role semantics

The six body-role controls prove that body type alone does not create the
owned-form property entry. An owner default/auxiliary reference creates the
managed-form role entry. Isolated assignments on both platforms establish
the wire values, and all ten pairwise collisions establish their priority:

| Owner role | Wire code | Priority |
|---|---:|---:|
| Object | 0 | 1 |
| List | 4 | 2 |
| Choice | 5 | 3 |
| Folder | 1 | 4 |
| FolderChoice | 6 | 5 |

Default and auxiliary references use the same role. A schema without the
named owner property contributes nothing to it. Priority is not numeric
minimum. `IncludeHelpInContents` changes the registry flag independently;
it does not create a role entry for an unreferenced form.

Deliberately colliding owner/form UUID hashes exposed a separate ordering
rule: initial property keys for all physical owners precede owned-form role
keys, followed by the global key. Registry preorder stays unchanged. The
existing measured hash-container model then reproduces the native bytes.
The common-form root property order is preserved.

## Permanent coverage and checks

Generated cases cover both profiles, complete physical owner/member plans,
form class/parent bindings, role values and all pairwise collisions,
unreferenced/help controls, bundle preservation, missing/shared/unlisted
identities and configuration-module-group aliases. Malformed descriptor
wrappers, purposes, versions, reserved header fields and compressed/body
framing refuse before publication. Missing separators and trailing material
use the shared strict lexer rather than a second parser.

Affected package tests, dependent apply tests, all-target clippy, formatting,
the staged physical-adapter policy guard and pinned OpenSpec strict
validation are recorded in the private component manifest. Policy adds only
the two reviewed new-file registrations and one diagnostic occurrence,
preserving every historical baseline entry. Parent integration owns the
complete required CI and fresh independent review.

The full #817 objective remains open. Ordinary forms, help-page assets,
templates, reports/SKD and the other unimplemented metadata families remain
explicit admission gaps. The retained PostgreSQL form source also contains
a Report/SKD template; filtering those entries would not be whole-config
native parity. No such filtered equality is claimed here.
