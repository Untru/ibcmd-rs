# Physical-adapter policy guard

Run `pwsh -File tools/validate-physical-adapter-policy.ps1 -RepositoryRoot .`
and `pwsh -File tools/validate-physical-adapter-policy.ps1 -RepositoryRoot .
-SelfTest`.

The guarded production slice is `src/module_blob.rs` plus the non-test Rust
modules under the `crates/` directories that hold code moved out of it and out
of the former `src/mssql_dump/` (`$GuardedCrateDirectories`):
`crates/ibcmd-dump/src/` (the exporter itself, formerly `src/mssql_dump/`; see
the last section), `crates/ibcmd-1c-text/src/` (the 1C braced-text primitives and scalar fields,
and the source tree's file-name segment, formerly in `src/mssql_dump/mod.rs`,
`source_assets.rs` and `refs.rs`),
`crates/ibcmd-1c-vocab/src/` (the platform-type, standard-attribute, style and
command vocabularies, formerly in `src/mssql_dump/mod.rs`, `source_assets.rs`
and `command_interface.rs`; the role-right vocabulary, formerly in
`src/mssql_dump/role_rights.rs`; and the standard-picture table, formerly
`src/metadata_model/standard_pictures.rs`, which was outside the slice and
joined it with its 221 identifiers, and the compiler's built-in type table,
formerly in `src/metadata_model/types.rs`, which was outside the slice and
joined it with its 103 identifiers and one prefix check),
`crates/ibcmd-form-body/src/` (the form
body reader `form_body.rs`, formerly `src/mssql_dump/form_body.rs`; the
indexes, compatibility rules and timing report it is given, formerly in
`src/mssql_dump/mod.rs`, `refs.rs`, `dcs.rs`, `source_assets.rs`, `timing.rs`
and `form_ref_index.rs`; and the form body record, the event block and
adoption model, the 8.5 layout down-conversion with its group event table and
the data-composition normalizer it reads, formerly in `src/module_blob.rs`,
`src/mssql_dump/form_extension.rs`, `form/layout_8_5_1.rs`,
`form/xml_2_21_writer.rs` and `dcs.rs`; the record's reader with the physical
layout of its Form Attributes tail and the braced-record text primitives both
read, formerly in `src/module_blob.rs`; and the upgrade of an older platform's
root-`42` form body the reader applies first, formerly
`src/module_blob/form_root_42.rs`, which was outside the slice and joined it
with its 22 record tags), `crates/ibcmd-metadata-blob/src/` (the packers of
a configuration's stored bodies from their XML sources, with the source
context they read, formerly `src/module_blob.rs`, which keeps the
command-line wrappers and the entry points that read the rest of the root
and stays in the slice; and the role-rights writer, formerly in
`src/compiler/bodies/`, and the metadata XML element tree, formerly
`src/metadata_model/xml.rs`, which were outside the slice and joined it with
their records), `crates/ibcmd-form-writer/src/` (the native form body writer,
formerly in `crates/ibcmd-metadata-blob/src/lib.rs` with the dynamic-list,
chart and planner writers it calls; its 2.21 route, formerly
`src/mssql_dump/form/{load_8_5_1,xml_2_21_writer,xml_2_21_order}.rs`; the
entry points that dispatch among them, formerly in `src/module_blob.rs`; and
the adopted-form compile, formerly `src/mssql/offline_compile/adopted_form.rs`,
which was outside the slice and joined it with its records),
`crates/ibcmd-module-blob/src/` (the module blob
codec, the raw deflate helpers and digests, the raw-deflated packer and the
versions-blob patcher, formerly in `src/module_blob.rs`; the raw inflater,
formerly in `crates/ibcmd-1c-vocab/src/support.rs`; and the anyhow wrapper of
the V8 container, formerly `src/v8_container.rs`, which was outside the slice
and joined it with no occurrence) and
`crates/ibcmd-moxel/src/root_helpers/`.  Code that leaves the slice for a
crate takes the slice with it: its directory is listed
there and its baseline entries move to the new path in the same change, never
dropped.  Every `*.rs` file below a listed directory is scanned, so a file added
there is in the slice at once and fails as unbaselined until its record is
reviewed, a file deleted from one fails while its record is in the baseline,
and a listed directory that is missing fails the guard.  A crate made
only of moved code is listed by its `src/`.  The MOXCEL decoder itself
(`crates/ibcmd-moxel`, formerly `src/mssql_dump/moxel.rs` and `mxl_ir.rs`) was
outside the slice and stays outside it, so only the module directory that holds
what it took from the slice is listed; its root entry points in
`crates/ibcmd-dump/src/mssql_dump/moxel_entry.rs` (formerly
`src/mssql_dump/moxel_entry.rs`) are guarded.
A module the compiler reads only for tests is not production and is left out
with every file below its directory: the guard finds it from the declaration
`#[cfg(test)] mod name;` (also `pub`, or with other attributes) in a scoped
file, so `tests.rs`, `tests/`, `metadata_order_tests.rs` and
`revision_mix_tests.rs` need no listing and the next `*_tests.rs` file needs
none either.  A module with a
`#[path = "..."]` attribute is not resolved and stays guarded.  Inline items are
excluded only when their `cfg(...)` predicate requires `test=true`; ambiguous
or partly-production predicates remain guarded.  Schema-owned accessor calls without local literals
add no inventory.  This intentionally does not cover `src/source_oracle.rs`,
CLI/parity documentation, or MXL/MOXL production.

The baseline holds hashes and counts only.  A new scoped file, occurrence, or
increased count fails; removing entries from source passes.  To intentionally
add a reviewed compatibility policy, run the validator with `-WriteBaseline`,
inspect the hash-only diff alongside the source change, and commit both.  Do not
use a baseline refresh to conceal unrelated literals.  Fingerprint inputs
canonicalize CRLF and bare CR to LF, so platform line endings do not churn the
baseline.  A fingerprint hashes the whole logical statement around the literal,
and the scanner's paren depth runs across the file, so code that moves can
change fingerprints without changing its literals: a `const` made `pub`, or a
`match` whose arms the scanner splits differently in the new file.  A move
edits the baseline record by record, lists every changed fingerprint, and keeps
the records of files it does not touch, stale ones included.

`crates/ibcmd-metadata-source/src/` also belongs to the guarded slice. It
holds the `MetadataSource` trait through which the writers read the source
tree, which the packers' source context implements, and the source bytes and
memoised-answer types the trait returns, formerly in
`crates/ibcmd-metadata-blob/src/lib.rs`. The moved types hold no guarded
literal, so its one file joins the baseline with no occurrence and no record
of `ibcmd-metadata-blob` changes.

`crates/ibcmd-compiler-families/src/` also belongs to the guarded slice. It
contains the native family compilers, their bootstrap artifact/graph/identity
types, compiler axes and profile loader, formerly outside the slice under
`src/compiler/` and `src/profile_registry.rs`. All 798 existing production
fingerprint records join the slice unchanged; the move changes no fingerprint
or occurrence count. The earlier baseline records, including stale records,
remain untouched. The loader still embeds the canonical workspace `profiles/`
documents, with adjusted relative include paths and unchanged provenance names.
The subsequent mechanical clippy cleanup folds the identity collector's nested
configuration check into a short-circuiting let chain. Its one name-policy
fingerprint changes from
`06f20cdf6d98a912cc6698719fda5b234053dbc39bd3a4a6708ba1332a9289fb` to
`a1eb8c22ec2bfbf1d9159e97d2da8911a0a0d134b01e0e3abca8a2a4dc644539`,
with category and occurrence count (one) unchanged.

`crates/ibcmd-sql/src/` contains the database clients formerly in `src/sql/`,
which were outside the slice. Eight production files join it with their four
existing fingerprint records unchanged. The feature-gated live test module
stays excluded by its test-only declaration. All earlier records, including
the two stale records, remain unchanged.

`crates/ibcmd-restructure-engine/src/` and the existing portable model crate's
new `crates/ibcmd-restructure/src/descriptor/` directory also belong to the
slice. The engine holds the native restructuring planner, caches, database
execution and search-information records formerly under `src/restructure/`
and `src/mssql_config_apply/si.rs`, plus the apply model's text primitives.
The descriptor directory holds the shared object layouts and adoption
identity formerly under `src/metadata_model/objects*.rs` and
`src/mssql_dump/extension/mod.rs`. The portable model crate's earlier source
stays outside this slice, as the earlier MOXCEL decoder does. All 132 earlier
file records, including stale records, remain unchanged. Thirty-eight new
production file records join with their 300 existing fingerprint records.
The two public descriptor UUID constants retain their values and counts;
their fingerprints change only because `pub(crate)` becomes `pub`. The exact
before/after records are listed in the extraction's evidence. No baseline
refresh is used. Root CLI/settings/apply adapters remain in the root.

The guard tokenizes logical Rust statements outside comments and provably
test-only items, including multiline, raw-string, escaped-string and char forms.
It conservatively inventories immediate XML sink fragments and literal
concatenations.  It remains lexical inventory governance, not a full Rust parser
or general data-flow analysis, and cannot replace migration of XML policy into
schema-owned writers.

The standard common-command-group table in
`crates/ibcmd-1c-vocab/src/command_groups.rs`, formerly
`src/mssql_dump/mod.rs::COMMON_COMMAND_GROUPS`, is part of the same guarded
vocabulary directory. Its eleven existing UUID fingerprints and occurrence
counts move unchanged, record by record. The root retains its crate-visible
alias. All other existing file records, including stale records, remain
unchanged; neither the scope nor the baseline is regenerated.

`crates/ibcmd-dump-readers/src/` follows the same rule. The additional-index
reader, its owner model and the evidence-bound Configuration properties reader
moved from `src/mssql_dump/{additional_indexes,configuration_properties_evidence}.rs`.
Their two baseline file records move to the corresponding crate paths. All 11
existing additional-index fingerprint records keep their category, hash and
count; the Configuration reader and the new crate root have empty occurrence
lists. No fingerprint changes. Every other file record is preserved, including
the stale `config_dump_info.rs` and `incremental.rs` records. The source assets
module keeps the former owner-type path through an alias. Only existing text
and metadata-writer crates replace root aliases; no parsing policy changes.

Step 5f-1 of #559 (the form writer's preparation) adds three files to
guarded directories. `crates/ibcmd-1c-text/src/namespaces.rs` holds the 2.21
palette namespace rule, formerly in `src/mssql_dump/source_assets.rs`; its
four records (one `name-special-case`, three `xml-policy`) move unchanged.
`crates/ibcmd-1c-text/src/brace_list.rs`, the brace-list field splitter
formerly in `src/external/brace.rs`, and `crates/ibcmd-form-body/src/form_layout.rs`,
the stored form layout formerly in `src/platform/mod.rs`, were outside the
slice and join it with no occurrence. In `src/mssql_dump/form/xml_2_21_writer.rs`
one `xml-policy` fingerprint changes around an unchanged literal, because the
statement now names `ibcmd_form_body::parse_form_event_block` by its crate
path: `141bb3eb8dce1bd7cb7f0477f893d0e98d2e920fdd384fbb8d1c6311d39817a8` to
`3d272659525c543c2c5a548b0eec5ba3c5561a10d5023edb09bb1d094603420e`, count one.
Every other record, the two stale ones included, is unchanged.

### #884: Bounded PostgreSQL first repair

`crates/ibcmd-config-apply/src/postgres_apply/repair.rs` joins the existing
guarded crate as one empty-occurrence record. The typed schema and owned
physical protocol constants select the exact models and catalog roles.
The synthetic loopback module is test-only. Every prior file record,
fingerprint and count is unchanged.

Step 5f-2 of #559 moves the native form writer into `crates/ibcmd-form-writer/src/`.
The six whole files (`dynamic_list.rs`, `form_chart.rs`, `form_planner.rs`
from `crates/ibcmd-metadata-blob/src/`, and `form/load_8_5_1.rs`,
`form/xml_2_21_writer.rs`, `form/xml_2_21_order.rs` from
`src/mssql_dump/form/`) keep their records unchanged. The 2 088 records
(2 259 occurrences) of `crates/ibcmd-metadata-blob/src/lib.rs` go to the file
that holds each statement now: 1 605 / 1 742 to `crates/ibcmd-form-writer/src/lib.rs`
and 492 / 518 to `crates/ibcmd-metadata-blob/src/lib.rs`; eight records whose
statement is in both files split their count between them. Two fingerprints
change around an unchanged literal, count one each: `NATIVE_ZERO_UUID`
became `#[doc(hidden)] pub` for the packers (`uuid-literal`
`79321f56ff08c266e5bef695e597cbdb4703976af4543fa7f65d71ba384dd082` to
`739a0a806368259e55cc24fa2c21b12f3469d183731d2b01c8eeda2bdea78696`), and
the `b"BaseForm"` prefilter of `compile_native_form_body_through` moved from
`src/module_blob.rs` into the crate's `lib.rs`, its statement naming
`crate::adopted_form::` (`name-special-case`
`c75167dd7e5bd797140c48ef96cea1ccdada78ea1a954d18d29d6a2cbfd43e3e` to
`2047a68de8f2eab7285e22838c5231b344c7cd023239685ad0d51e32ae8de552`).
`src/module_blob.rs` stays in the slice with no occurrence.
`crates/ibcmd-form-writer/src/adopted_form.rs` was outside the slice and
joins it with its 32 records (33 occurrences). Every other record, the two
stale ones included, is unchanged.

`crates/ibcmd-compiler-readiness/src/` and `crates/ibcmd-parallel/src/` also
belong to the slice. The first holds the compiler's bootstrap-readiness
manifest and build preflight, formerly `src/compiler/readiness.rs`; it still
embeds the canonical workspace `compatibility/bootstrap.json`, with an
adjusted relative include path. The second holds the process-wide worker
pools, formerly `src/parallel.rs`, whose root module re-exports them so the
pool and requested-worker state keep one owner. Both files were outside the
slice and join it with no occurrence. Every other record, the two stale ones
included, is unchanged.

The compiler-coordinator preparation of #559 moves the base-free
command-interface writers and what they read out of the root, in three
guarded directories:
- `crates/ibcmd-1c-vocab/src/`: the stored command-interface codes
  (`COMMAND_INTERFACE_PLACEMENTS`, `HOME_PAGE_WORK_AREA_TEMPLATES`, the
  standard panel definitions) go to the new `command_interface.rs`, and
  `command_interface_standard_command_for_code` to `commands.rs`, all from
  `src/mssql_dump/command_interface.rs`. Their 16 records (5
  `uuid-literal`, 11 `name-special-case`) move unchanged, record by record;
  the root keeps crate-visible aliases.
- `crates/ibcmd-compiler-families/src/compiler/bodies/`: the body-profile
  selection (`mod.rs`, formerly in `src/compiler/bodies/mod.rs`) and the
  command-interface and interface-asset codecs (`command_interface.rs`,
  `interface_assets.rs`, formerly `src/compiler/bodies/`) were outside the
  slice and join it: `mod.rs` with no occurrence, `command_interface.rs`
  with 8 records (1 `uuid-literal`, `NIL_UUID`; 7 `name-special-case`, the
  stored codes `"0"`/`"1"` and the `"B"` type tag) and
  `interface_assets.rs` with 3 `uuid-literal` (`NIL_UUID` and the client
  application group and panel markers).
- `crates/ibcmd-metadata-blob/src/interface_assets.rs`: the writers,
  formerly `src/module_blob/interface_assets.rs`, which was outside the
  slice (only `src/module_blob.rs` itself is scanned), join it with their 51
  records (1 `uuid-literal`, 34 `name-special-case`, 16 `xml-policy`). The
  three entry points that moved with them from `src/module_blob.rs` held no
  record. The mechanical clippy fixes that follow change two of the 51
  fingerprints around unchanged literals, count one each:
  `name-special-case` `3d91910acab3e05a938ebf1f16b28b9f6adf360ab3407255072b188c8876d7b1`
  to `615f82b54916833454c163b18af6032fc0338f0dc73208564b88eb8fa5b7ab5c`
  (an `else if` folded into a let chain) and `xml-policy`
  `2276ddf5fa7ac2b23903956bd92e99361daa8ef50f1b24c9bc698e3db30e019a` to
  `593ef6aa56a2e5ddcabd698a0e9d99fd1d4b294d1fa3d3445f48ce1dcacefd16`
  (`a == !b` written `a != b`).
No directory is added to `$GuardedCrateDirectories`. Every other record, the
two stale ones included, is unchanged.

`crates/ibcmd-compiler/src/` also belongs to the slice (#559, the compiler
coordinator). It holds the coordinator formerly under `src/compiler/`
(`mod.rs`, `bootstrap.rs`, `root.rs`, `version.rs`, `versions.rs`,
`overlay.rs`, `external_intake.rs`, `external_owned.rs`, `identity.rs`), the
managed-form codec and the template kind formerly in `src/compiler/bodies/`
(`form.rs`, `template_kind.rs`) and `src/file_identity.rs`. All of them were
outside the slice and join it with their 167 records (169 occurrences):
- `compiler/bootstrap.rs`: 88 `name-special-case` records, 90 occurrences
  (the source tree's `.xml` and `MetaDataObject`, the Configuration root's
  child family kinds and the Configuration property names it projects), and
  4 `xml-policy` (the placeholder values of its property-projection
  refusals);
- `compiler/root.rs`: 58 `uuid-literal` (the Configuration family slot
  table, the class ids and `NIL_UUID`) and 1 `name-special-case`
  (`"Configuration"`);
- `compiler/external_intake.rs`: 3 `name-special-case` (`ChildForms`,
  `ChildTemplates`, `.xml`);
- `compiler/external_owned.rs`: 4 `name-special-case` (`TemplateType`,
  `.xml`, `.txt`, `text/`);
- `compiler/bodies/template_kind.rs`: 8 `name-special-case` (the template
  kind names `TemplateKind::parse` matches);
- `compiler/bodies/form.rs`: 1 `xml-policy` (the `"<absent>"` layout marker
  of a refusal);
- `lib.rs`, `file_identity.rs`, `compiler/{mod,identity,overlay,version,versions}.rs`
  and the two facades `compiler/bodies/mod.rs` and `compiler/families/mod.rs`:
  none.
The root's facades (`src/compiler/mod.rs`, `src/compiler/bodies/mod.rs`,
`src/file_identity.rs`) stay outside the slice. No fingerprint changes. Every
other record, the two stale ones included, is unchanged.

`crates/ibcmd-platform/src/` also belongs to the slice (#559, the portable
platform contract). Its `lib.rs` holds the portable platform registry
formerly in `src/platform/mod.rs`, which was outside the slice; it joins it
with 4 `name-special-case` records, count one each: the `"8.3"` and
`"8.5.1"` arms of `parse_form_layout` (the `platform.form_layout` values)
and the `"2.20"` and `"2.21"` arms of `build_entry` (the
`platform.xml_format` values). `tests.rs` is a test-only module. The root's
`src/platform/mod.rs` stays outside the slice. No fingerprint changes.
Every other record, the two stale ones included, is unchanged.

`crates/ibcmd-metadata-model/src/` also belongs to the slice (#559, the
metadata model). Its `metadata_model/` holds the model formerly under
`src/metadata_model/`, which was outside the slice; the 34 production files
join it with their 1 312 records (1 344 occurrences: 350 `uuid-literal`, 902
`name-special-case`, 92 `xml-policy`). The largest are `export.rs` (153
records), `objects_parts.rs` (125), `common.rs` (105), `export_names.rs` (84),
`root.rs` (81), `registers.rs` (76), `registers_parts.rs` (74) and
`common_export.rs` (62); `lib.rs`, `metadata_model/brace.rs` and
`metadata_model/objects.rs` have none. `metadata_model/slot_evidence_tests.rs`
and `test_scratch.rs` are test-only modules. The root's facade
(`src/metadata_model.rs`) and the tests that stay in the root
(`src/metadata_model/{collection_tests,external_data_source}.rs`) are outside
the slice. Each record equals the one a scan of the same file as it stood
under `src/metadata_model/` gives: the move's edits (the `ibcmd_parallel`
import, rebased `include_str!` paths, `#[doc(hidden)] pub` items) and the
clippy fixes that follow change no fingerprint. Every other record, the two
stale ones included, is unchanged.

`crates/ibcmd-mssql-live/src/` also belongs to the slice (#559, the MSSQL
main activation and its live track). It holds the modules formerly at
`src/{mssql_platform_profile,profile_process,rac_process,mssql_main_activation,mssql_live_continue,mssql_live_gate,mssql_recovery_artifact,mssql_live_artifact,mssql_artifact,mssql_worker_switch}.rs`
and the managed worker's lifetime authority formerly under
`src/mssql_managed_worker{.rs,/}` (`child`, `command`, `identity`, `native`,
`native/authentication`, `undo`), all outside the slice. Its 18 production
files join it with 36 `name-special-case` records (37 occurrences):
`mssql_main_activation.rs` 13, `mssql_platform_profile.rs` 8,
`mssql_live_continue.rs` 5, `mssql_recovery_artifact.rs` 3,
`mssql_live_artifact.rs` 2, `mssql_live_gate.rs` 2,
`mssql_managed_worker/native.rs` 2 (3 occurrences) and
`mssql_managed_worker/undo.rs` 1; the other ten have none. The test files
(`mssql_managed_worker/{tests,undo/tests,native/census_observer_tests,native/authentication/tests}.rs`,
`test_scratch.rs`) are test-only modules. Each record equals the one a scan
of the same file as it stood under `src/` gives, except two whose statement
a clippy fix rewrote around unchanged literals in `mssql_live_artifact.rs`
(`name-special-case`, count one each): `"ibcmd-recovery-"`
`f66333428b825d39464b92a66eb98c887e622b26973f9b5b280ecdd7d758cc77` to
`c767f1c57d7ecc242aa56303c259fdb52d8535cd46d4257f1b5ec588fcd38fab`, and
`".pack"` `3aed7d93c8326c1cd357da9d39bb2a72a3d544c8b58e8a256604ae748b2ca2f4`
to `e3e923154d2b4d5f7c65fd510342f4bc6bee1900cff91eec54e148c16527b63b`. The
root's facades and the managed worker's command glue
(`src/mssql_managed_worker/cli.rs`) stay outside the slice. Every other
record, the two stale ones included, is unchanged.

The body codecs of #559 join `crates/ibcmd-compiler/src/`, which is already
in the slice. `compiler/bodies/{dcs,mxl,mxl_native,predefined,rights,support,template}.rs`,
formerly under `src/compiler/bodies/`, were outside the slice and join it
with 452 records (464 occurrences):
- `compiler/bodies/mxl_native.rs` (the spreadsheet writer): 424 records,
  431 occurrences (13 `uuid-literal`; 321 `name-special-case`, 326
  occurrences; 90 `xml-policy`, 92 occurrences);
- `compiler/bodies/rights.rs`: 1 `uuid-literal`, 9 `name-special-case`
  (10 occurrences);
- `compiler/bodies/dcs.rs`: 4 `name-special-case` (5 occurrences), 2
  `xml-policy` (3 occurrences);
- `compiler/bodies/predefined.rs`: 2 `uuid-literal`, 4 `name-special-case`;
- `compiler/bodies/mxl.rs`: 4 `name-special-case`;
- `compiler/bodies/template.rs`: 2 `name-special-case`;
- `compiler/bodies/support.rs`: none.
`compiler/bodies/dcs_2_21.rs`, formerly `src/mssql_dump/dcs_2_21.rs`, keeps
its 4 `xml-policy` records unchanged at the new path. Each record equals the
one a scan of the same file as it stood under `src/` gives: the edits that
prepared the move (crate paths, the rights codec's extension parameter,
`#[doc(hidden)] pub` items), the move's own (rebased fixture paths, the
spreadsheet profile fixture's `test-fixtures` gate, the split-out root
tests) and the clippy fixes that follow change no fingerprint. The root's
facades and the tests that stay in the root
(`src/compiler/bodies/{mxl_native_root_tests,mxl_root_tests}.rs`) are
outside the slice. Every other record, the two stale ones included, is
unchanged.

`crates/ibcmd-apply-check/src/` also belongs to the slice (#559, the
restructuring check of a configuration apply). Its `apply_check/` holds the
check formerly under `src/apply_check/`, which was outside the slice. The
crate's 19 guarded files join it with 163 records, 164 occurrences (11
`uuid-literal`, 109 `name-special-case`, 43 `xml-policy` records with 44
occurrences):
- `apply_check/roles.rs`: 46 `name-special-case`;
- `apply_check/rules.rs`: 27 `name-special-case`;
- `apply_check/trees.rs`: 8 `name-special-case`, 1 `xml-policy` (2
  occurrences);
- `apply_check/dbtree.rs`: 2 `name-special-case`, 3 `xml-policy`;
- `apply_check/s1.rs`: 5 `name-special-case`;
- `apply_check/plan.rs`: 4 `name-special-case`;
- `apply_check/upgrade.rs`: 3 `uuid-literal`, 1 `name-special-case`;
- `apply_check/check.rs` and `apply_check/model.rs`: 2 `name-special-case`
  each;
- `apply_check/dbtree_tests.rs` (5 `uuid-literal`, 9 `name-special-case`,
  15 `xml-policy`) and `apply_check/trees_tests.rs` (3 `uuid-literal`, 3
  `name-special-case`, 24 `xml-policy`): unit tests, but their modules are
  declared with `#[path = "..."]`, which the guard does not resolve, so they
  stay in the slice;
- `lib.rs`, `apply_check/{mod,cli,descriptor,root_row,rule_id,sql,tree_diff}.rs`:
  none.
`apply_check/{corpus_tests,record_format_tests,s1_matrix_tests,s1h_corpus_tests}.rs`
and `test_scratch.rs` are test-only modules. The root's facade
(`src/apply_check.rs`) stays outside the slice. Each record equals the one a
scan of the same file as it stood under `src/apply_check/` gives: the move's
edits (the crate paths of two `module_blob` imports, a rebased
`include_str!` path) and the clippy fixes that follow change no
fingerprint. Every other record, the two stale ones included, is unchanged.

`crates/ibcmd-cancel/src/` also belongs to the slice (#559). Its `lib.rs`
is the process-wide cancellation flag formerly `src/cancel.rs`, which was
outside the slice; the root's `cancel` module re-exports it, so the flag
keeps one owner. The file joins the slice with no occurrence. Every other
record, the two stale ones included, is unchanged.

The config-apply seams of #559 change the slice in two places:
- `crates/ibcmd-mssql-live/src/mssql_main_activation.rs` takes the main
  activation's inputs (`read_activation_inputs`, `allowed_activation_targets`
  and the marker rule), formerly in `src/mssql.rs`, which was outside the
  slice. The statement that names the three service rows
  (`"root" | "version" | "versions"`) joins it with three
  `name-special-case` records, count one each; the file's other records are
  unchanged.
- `crates/ibcmd-dynamic-generation/src/` also belongs to the slice. Its
  `lib.rs` is the dynamic-generation overlay formerly
  `src/mssql_dump/dynamic_generation.rs`, with its process-wide registry of
  installed overlays and `stored_row_name`, formerly in
  `src/mssql_dump/mod.rs`. The moved file held no occurrence: the crate's
  `lib.rs` joins with an empty record, and the root's facade at the old path
  keeps that path's empty record. The live lab test
  (`src/mssql_dump/dynamic_generation/live.rs`) is a test-only module.
No fingerprint changes. Every other record, the two stale ones included, is
unchanged.

`crates/ibcmd-config-apply/src/` also belongs to the slice (#559). It holds
the own configuration apply, formerly `src/mssql_config_apply/` (without
the developer command, which stays in the root as
`src/mssql_config_apply_command.rs`), the S1 structural gate, formerly
`src/restructure/s1.rs`, and the guard of its structure phase, formerly
`src/restructure/size_guard/phase.rs`; all were outside the slice. Its
production files join with 212 records (214 occurrences):
- `mssql_config_apply/dynamic_overlay.rs`: 25 records;
- `mssql_config_apply/dynamic_metadata.rs`: 23;
- `mssql_config_apply/dynamic.rs`: 14;
- `mssql_config_apply/mod.rs`: 11;
- `mssql_config_apply/gate.rs`: 7;
- `mssql_config_apply/objects.rs`: 5;
- `mssql_config_apply/params_marker.rs`: 4;
- `mssql_config_apply/{dynamic_platform85,model,recovery,removals}.rs`: 3
  each;
- `restructure/s1.rs`: 2 `name-special-case`;
- `mssql_config_apply/registrations.rs`: 1;
- `mssql_config_apply/{gate_parts,objects_analysis,removals,synonyms}_tests.rs`
  (10, 27, 54 with 56 occurrences, and 17 records): unit tests, but their
  modules are declared with `#[path = "..."]`, which the guard does not
  resolve, so they stay in the slice;
- `lib.rs`, `restructure/mod.rs`, `restructure/size_guard/phase.rs` and
  `mssql_config_apply/{check_gate,errors,si,sqlgen,synonyms,versions}.rs`:
  none.
`mssql_config_apply/dynamic/activation_tests.rs`,
`restructure/{tests_s1,tests_plan,tests_sections}.rs` and `test_scratch.rs`
are test-only modules. The root's facades (`src/mssql_config_apply.rs`,
`src/restructure/s1.rs`) stay outside the slice. Each record equals the one
a scan of the same file as it stood at its old path gives, except two: the
clippy fix of the S1 gate's blocker filter changes the statement that holds
its two `name-special-case` records, whose fingerprints change with it
(category, count and literal unchanged):
- `"deleted"`: `797728d2303e010ac925f5f8d2c8ca4d0cb3fc0e537cf952b95d27771a6abb42`
  -> `33d61819e63890a2c8292d9506c27226dc1be273779940a5905940772c412a83`;
- `"root"`: `0c8ac485677fde8beacc402785e5960dcc28442d8eb3846e67575e2d53f1b32e`
  -> `6d47de36a6e7b6b493fc52ea5725d0fb774c94b196483bd62f9079f419200cd9`.
Every other record, the two stale ones included, is unchanged.

The exporter's prerequisite leaf modules of #559 join the slice in four
crates; all of them were outside it:
- `crates/ibcmd-dump-readers/src/` (already listed) takes
  `metadata_owner_graph.rs`, formerly `src/metadata_owner_graph.rs`, with
  41 records (45 occurrences: 19 `uuid-literal`, 22 `name-special-case`);
  `external/brace.rs`, formerly `src/external/brace.rs`, with none; and
  `extension/adoption.rs` (4 `name-special-case`, 1 `uuid-literal`) and
  `extension/predefined.rs` (10 records, 12 occurrences: 5
  `name-special-case`, 5 `xml-policy`), formerly under `src/extension/`.
- `crates/ibcmd-sql/src/` (already listed) takes `runtime_evidence_schema.rs`,
  formerly `src/runtime_evidence_schema.rs`, with 13 records (5
  `name-special-case`, 8 `xml-policy`).
- `crates/ibcmd-platform-spec/src/` (new) holds `legacy_version.rs`,
  `platform/mod.rs` and `adapters/mssql_legacy.rs`, formerly at the same
  paths under `src/`: `mssql_legacy.rs` with 1 `uuid-literal` (the nil
  uuid), the others and `lib.rs` with none. `platform/tests.rs` is a
  test-only module.
- `crates/ibcmd-mssql-extensions/src/` (new) holds
  `mssql_extension_stage.rs`, formerly `src/mssql_extension_stage.rs`, with
  9 `name-special-case` records; `lib.rs` has none.
Each record equals the one a scan of the same file at its old path in the
commit before its move gives. The 19 `uuid-literal` records of
`metadata_owner_graph.rs` differ from a scan of the file before #559's
preparation of it, because the statements that hold them changed from
`pub(crate) const` to `pub const`; they were not in the baseline before.
The root's facades (`src/platform.rs`, `src/adapters/mod.rs`,
`src/mssql_extension_stage.rs`, `src/external/mod.rs`,
`src/extension/mod.rs`) stay outside the slice. No baseline fingerprint
changes. Every other record, the two stale ones included, is unchanged.

The seams the exporter needs before it moves (#559) add two files to the
slice, both from outside it and neither with a guarded literal, so each
joins with an empty record: `src/mssql_dump/args.rs`, the exporter's two
command-line argument structs, formerly in `src/cli.rs`; and
`crates/ibcmd-module-blob/src/deleted.rs` (the crate is already listed), the
`deleted` row of an import, formerly in `src/mssql/override_stage.rs`. The
engine's lock, formerly in `src/stored_objects.rs`, joins
`crates/ibcmd-cancel/src/lib.rs` (already listed) and adds no record. The
root's re-exports (`src/cli.rs`, `src/mssql/override_stage.rs`,
`src/stored_objects.rs`) stay outside the slice. No baseline fingerprint
changes. Every other record, the two stale ones included, is unchanged.

The exporter's root-only preparation for its move into a crate (#559)
names the crates behind the root's composite facades in
`src/mssql_dump/`. Two `name-special-case` fingerprints of
`src/mssql_dump/source_assets.rs` change around unchanged literals, count
one each, because their statements now name
`ibcmd_compiler_families::compiler::families::assets::{SourceAssetRegistry,
SourceAssetRole}` instead of the root's `crate::compiler::families::assets`
path: `"CommonPicture"`
`48fe7234b66ec2400abe453b4f2a22a38006b065fb96abc1cb02267cec7f9817` to
`6d545f63e45cfe84d27f1e6fd27333bb71e62190e4f3141d5788c2104215796f`, and
`"XDTOPackage"`
`9c39df022e204d74129422ad98ac80f42533f7b5973d0268de41ad8d3ba2bcd5` to
`c43a0be548e99c0b625d852691ddf5ca677a9267c81afaa1bf43c4160d182f88`. The
exporter's tests that call root-only code moved into
`src/mssql_dump/root_tests.rs`, a test-only module. Every other record,
the two stale ones included, is unchanged.

The exporter's move into its crate (#559) takes the rest of
`src/mssql_dump/` out of the root. Its 50 Rust files move to
`crates/ibcmd-dump/src/mssql_dump/`, and `crates/ibcmd-dump/src/` joins
`$GuardedCrateDirectories`. The script's hard-coded scan of `src/mssql_dump/`
goes, and its self-test fixtures build under the crate's path. The root keeps
its facade `src/mssql_dump.rs`, outside the slice, and two test-only modules
beside it, `src/mssql_dump/root_tests.rs` and `src/mssql_dump/live_moxel_probes.rs`.
The crate's `lib.rs` joins with an empty record. The 41 file records of
`src/mssql_dump/` change only their key, to the same path under
`crates/ibcmd-dump/`, record by record, with every occurrence entry
unchanged. Each of 39 of them equals a scan of its file at the old path.
The other two carry stale allowances on purpose:
`src/mssql_dump/config_dump_info.rs` (10 entries where a scan finds 3) and
`src/mssql_dump/incremental.rs` (10 where a scan finds 2), now
`crates/ibcmd-dump/src/mssql_dump/config_dump_info.rs` and
`crates/ibcmd-dump/src/mssql_dump/incremental.rs`. They are rekeyed
verbatim, stale entries included, as the earlier moves kept them, and no
entry is dropped or refreshed.

The edits that follow the move change nine fingerprints around unchanged
literals, count one each, in two files:
- `crates/ibcmd-dump/src/mssql_dump/mod.rs`, `uuid-literal`: the
  `#[expect(dead_code, …)]` attribute joins the statement of each of the five
  unused standard-picture constants:
  `6ff3ddbd-56e3-4ddf-a5bf-048c1e2dfb2f`
  `fc99d8a92482464a82994f08bef71c0a334c952bdc8e5f34a727c18105e84e80` to
  `5d1eecadf8c5b12ad51689e2e4c4a084f97872ace7643abf1c1633ab9fc25a35`;
  `283ecabd-aaed-41d1-ad46-6cca91c29120`
  `c8c95009044c7eef7ec7b59ee83ba953295b4b6d2c91d55dc538e69f5bb9f054` to
  `3905a699464adab632f0d9a63efc7bcebee044fc4e3542ea4ef00f267d9a004d`;
  `5b87ad1b-d8cc-43c1-b5c4-dc43613c518c`
  `96906dce7d268b47025e3f56be3d9455147a80595059d051b5c8fc50f25dcb54` to
  `f854474e7c4e5fbbc71b49c993fd39fe3477a89b73d0743fe7ef61168847d869`;
  `a064544f-6037-48ca-b19f-8ad63e43af23`
  `c819c72d663dc92bcd523ce0a6e78573ab40e394e1a8127ef49f138d86c7194a` to
  `9873bf60e539605d96bcfe2dc28f2aebb0df4e647d21e02257cc0e21abd8f964`;
  `f04794cb-c198-4172-86c3-649386013c85`
  `ffc9e3058b400941de60a957722fcaa859398441737f7ba9052244754dfea0c8` to
  `153eaefe7fc5a0048ff810c2df7fd15960a60d3a6cd845dde5e2eb55bf6b322b`;
- `crates/ibcmd-dump/src/mssql_dump/extension/mod.rs`, `uuid-literal`, the
  same for `EXTENDED_OBJECT_PROPERTY` (`9595ddd6-e72c-47ad-a156-672db811628c`):
  `395f7a63c294119a1fc3c03429c1568243b74ee73632060d72a8936caf6809ab` to
  `5c04568b9b9a65fa57b5d6f222c7596d6e9546c3c8986305a53a888fd3c3cc76`;
- `crates/ibcmd-dump/src/mssql_dump/mod.rs`, `name-special-case`, from the
  clippy fixes: `"ScheduledJob"`
  `f5d7efcf91c55d203583531aba372fd4609cd80bfcc0cc21cb011025c35ae238` to
  `9e7dc1ba451d00f000936dcf3a72f894257407dbe92566e394cd4b7f9e78d4a5` and
  `"EventSubscription"`
  `3267dd60ba445bf116d2d2e48b327833244dbac86417934bf0fbee056086736b` to
  `13e5751ff3fc55db57b1a95ee124c932412a0e3f6a37c5025a9b30153ab6942c` (an
  `if` folded into a let chain), `"DataProcessor"`
  `96eb06fe074c9e30e34e02601b92fa7edad57cb73c23e30268d6ebb48b96a342` to
  `7a30a52c2d3f649386ff8058df5a1e4faad390fa40c22999dc33ae3a8aadb29c` (a
  `then(…).unwrap_or_default()` written as `if … else`).
Every other record, the two stale ones included, is unchanged.

### Managed RAC connection inventory (#409)

The guarded inventory parser recognizes the exact quoted application values
`"AgentStandardCall"` and `"RAS"` measured in the authenticated 8.3.27.2342
[worker control](../docs/apply/evidence/issue409-worker-current.md). The parser
requires zero connection and session numbers, a nonnil connection UUID, and a
process UUID already bound to the owned worker or rotation cohort. It retains
every nonnil infobase ID and rejects an unclassified nil infobase. These two
application literals are RAC wire values. The earlier baseline proposed
fingerprints `1f0651a69e10055175d8253418508253855dd14c4df2c00bb2ca634b5c68f6a3`
and `5c21c719b776c682c8160f8607eee594aa5ab62919d4b0c5346d80828d2e5845`.
The current inventory scanner no longer detects either occurrence; the
integration registers the file with an empty inventory instead.

### Managed thin-client observation (#409)

The opt-in observer compares RAC's exact `1CV8C` value in the authenticated
session and connection inventories. The native 8.3.27.2342 worker control
records the two fields in its pre-handoff inventories. The baseline adds one
wire-value comparison in `mssql_managed_worker/native/observer.rs` with
fingerprint `0b336f436aaeaa84ffaefc30b919ea3e2f1210b6c0b9d59510334963fa203c32`.
The accompanying test file has an empty record. Other baseline records stay
intact.

### Local RAS binding for configuration-module publication (#345)

`mssql_platform_profile.rs` accepts the endpoint hosts `localhost`,
`127.0.0.1` and `[::1]`. The listener inspection verifies that the local RAS
and native agent processes match the selected platform and remain the same
across authenticated registration lookup. The baseline records the four
string fingerprints in the endpoint parse (three hosts and its error
message) and the PowerShell listener inspection, which the scanner detects
as XML policy because of its regex named capture. These literals describe
network and process identity.

The extension route on 8.3.27.2342 reuses this local binding. Its refactoring
changed four fingerprints around the existing endpoint and registration
literals in `mssql_platform_profile.rs`. The updated hashes are
`4edf6c3058819b8a245cda09fe3990e2f3d8b3900f748faaa84c6330cdfb2edb`,
`75bdf78fff531244f8c48fdb153fd17f86f462f10f2e316a550d3ceca52b11a0`,
`a5eb85d9ca18c376f1dc4c200ff9d602babcc25d1dbc14a3edc297a2f423487a` and
`f8cb17c0bf149edd5e8c7abf3c5bb17fd1ee9b1763c342cd247fcb4ab2c80a0d`.

The guarded undo capture compares `DataSize<DATALENGTH(BinaryData)` in
SQL because each native multipart row can carry the total object size.
The scanner classifies the SQL operator as XML-like text. The added
`xml-policy` fingerprint in `mssql_managed_worker/undo.rs` is
`7369086b38a0f86817e9ca8e4b60f2f395829289d501997fadaa07534357b5d7`.

### Exact managed-publication baseline reconciliation (#834, #345, #409)

The integration of #851 (which contains #834) reconciles the baseline per
file against its merge base; it preserves all unrelated master records,
including the PostgreSQL structural applications and SI classes. It does
not regenerate the baseline globally. Each retained new occurrence below
was matched against the unchanged physical-adapter scanner on the merged
source. These are infrastructure protocol values, not application object
names, UUIDs, physical metadata slots or exceptions for specific forms.

The following `name-special-case` fingerprints in
`mssql_managed_worker/native.rs` are the executable basenames used by the
exact-build image-fingerprint check (one each), not arbitrary command names:

| Image identity | Fingerprint |
| --- | --- |
| RAC | `95c4ef69ffd64579e18426f1bf66bed6adf404c28088890fff5bebe2530aa5af` |
| Agent | `e528d94886258ddd4d3e590aac34b69a60d0a7d69dd2384d6058693cb851f5cd` |
| Administration server | `dd26c1c6d6bb8d3c560412306aba9b82de9c8625ca35636d37d9a8811f67eff5` |
| Manager | `41ebd2e938d2dc229c9d3ff28e5d68ae1e56679882afefdf9d6e1e5cb871ee1f` |
| Worker | `26bd18e322a8b0bdbc4c3166f77a51f7e71df7594b81e18a084627622951ef9d` |
| Auxiliary DB process | `b97689ec632f532751687c99ae7cca7424bee9355c2077083669cb39e40fd31c` |
| Registration connector | `31a9bbb9f79827eb3b5d1c858e26e785c474bf31c5061cad625ab6d88a7b1dd3` |

The same file classifies only the structured census collector failure
protocol. It admits the corresponding CIM/TCP query or incomplete
observation labels, one occurrence each:

| Collector status | Fingerprint |
| --- | --- |
| CIM query | `ee25f70648a893e28047324049298f4460d0811b59b39c371e7b8b1d7c6093ba` |
| TCP query | `b5a9061ad0c451a5fa90583e5c41970ec36775010d3a20196697194b0adfec3c` |
| Owned incomplete | `8b53c24465c8b90a23f9bf4cc5b29bc31372940703462ed452269de64b367eb4` |
| Observer incomplete | `e8f1d4c1a719b782200e83e86435d648b5404e55c64fe3fba75e53de3dc48668` |

Six ordinary guarded failure-status arms check both numeric wire fields
against the exact string `"0"` (two occurrences per fingerprint):
`b2e5419bb834d9ca96bacbda187a90cbeca46d9b351fe33cd286b55dc18dfb80`,
`0250cf01079a058e287b0efd42c367b06934e6397d58c6184aac07814531b9ac`,
`b5102b2a7f39da09d8919de1224c4f7ed2a5827ac61dc3b0d170ae4ac0d14a33`,
`973baf4159374b876dd60faeb3ccbc5d54d451b05dacf1b01a3ebfb312faaff2`,
`0015437bef074c17af6670df2a39f8ae42d194b745b1af6319fc4adb3ef2992b`,
`35fce2e54ed16e6b40518306a6574a02d94973eb81c743fa0aa7e9b302e1afa5`.
The final new native.rs occurrence is the known SHA-256 of an empty output
in the measured denial receipt (`5c2d0290311badc9533152a95f9da8d490daab35b396d3d361bbbef60561b2cc`,
count one).

`mssql_live_continue.rs` now matches the authenticated RAC inventory's
`session` and `infobase` field labels, respectively
`cbc2f2cc41c88dc554ceff04fb6b83b775f0da617dfc15a8fecef0217074301b` and
`ee1311dc8772be6f907899c749e96ec3e06a8017149ad81dda4ad57a335adfeb`
(one each). The connector's unexpected registration-type diagnostic is
`2b96390fab0fe72b7e59d8989bd452d769685f2fd800d7cfa8b206f097800d3e`
(one). The local RAS listener script referenced above has one XML-policy
occurrence, `60c53ebf1f9097da5be7ddd81aca791bc79fab0f488fce0ca6e8adcc2ca0d078`.
Together with the four local endpoint fingerprints, observer wire value,
and multipart undo occurrence described above, these are the 28 new
fingerprint entries present in the current source.

Two additional proposed entries are absent from the scanner output on
the exact integrated source: `7b8fc711da0293ff03826a2e087f8570d6a2bd03a2b5fb6c1cc261f28628e8a2`
in native.rs and `e44af924030fd82991b2ac48d9fb6d35e2d4a29eac39a70e417e53713077f080`
in the platform profile. Like the two inventory entries above, these
would be newly stale allowances and are not added. The four superseded
merge-base entries actually removed by the PR remain removed.

## Common spreadsheet publication (#817)

The strict spreadsheet reader moved from the compiler into the shared
compiler families. Its new module
`crates/ibcmd-compiler-families/src/compiler/bodies/mxl.rs` joins the
inventory with zero occurrences. The binary signature now belongs to
`ibcmd_schema::common_resource::SpreadsheetTemplate`. No routing literal or
exception was added. All existing file records are preserved.

## Common data composition schema publication (#817)

The shared frame reader in
`crates/ibcmd-compiler-families/src/compiler/bodies/dcs_frame.rs`
joins the inventory without exceptions. Length-table arithmetic comes
from the standalone codec. The existing template enumeration selects the
body type. All previous file records are unchanged.

## Common graphical schemas (#817)

The stored drawing reader and embedded picture framing in
`crates/ibcmd-metadata-model/src/metadata_model/bodies_flowchart/`
join the inventory without exceptions. Record shapes use named fields and
the existing writer's enumeration domains. The shared graphical scheme
schema owns the native revisions. The two entries preserve every prior
file and occurrence.
