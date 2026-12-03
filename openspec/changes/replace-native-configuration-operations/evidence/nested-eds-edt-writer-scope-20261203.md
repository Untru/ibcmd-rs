# Nested EDS typed EDT: measured writer rules and approval scope

Issue #817, independent of the XML/CF/database EDS compiler. The sealed
`91fd16f26` compact 12-EDS-root conversion refuses `ExternalDataSource/ChildObjects/Cube`
on both XML 2.20 (8.3.27.2214) and XML 2.21 (8.5.1.1529). Experiment manifest
SHA-256 `ae2480a3f2b49bc9b6a0b7ac6ef44e9c3cb24f22e63d895d86ee2f78b1386f56`.
Each native source tree is only 30 files (138803 / 141100 bytes). The refusal
precedes any EDT publication, in morph1c Designer preflight: the production
root spec binds only `Table`; the vendor's `_generated/cube.rs` and
`_generated/dimension_table.rs` are explicitly **unverified drafts**, not
implementations.

## Independent installed EDT writer evidence

The Windows installed EDT release is 2025.2.3+30, executable SHA-256
`7bc5528fb322d007ebfdd0d1f50a5203a96374bf2844acc34ff60d95856cc7e4`.
Read-only inventory of its distributions establishes the following rules
without running EDT, copying installation files, or writing a laboratory cache.

| Installed artifact | SHA-256 |
|---|---|
| `com._1c.g5.v8.dt.metadata_18.0.100.v202602241426.jar` | `91ff6a08fdb672646f9e6f95de718b6dde6006678a41aa1c50ff90baffcb785d` |
| `model/MdClass.xcore` within that jar | `63085ed804f1a02854f3ed66d75fd6b6d39400bb57548dea34b6d4fab23d735d` |
| `model/MdType.xcore` within that jar | `d5589e66c9ffe3615fc3d90753fa17b290cbbfbccf4efc8dfe72a962031fac27` |
| `com._1c.g5.v8.dt.md_27.0.0.v202602241426.jar` | `ba177916f7775e765b8dc627c969e0bf7142a94af8d3d17c6c50176b7616921d` |
| `com._1c.g5.v8.dt.ide_4.1.600.v202602241426.jar` | `d88233feb0e7356acdd94566449cb72d8281bf75b72bc9083b071fa9ab4f865b` |

The metamodel distinguishes reference collections and inline objects:

| Owner | References to standalone descriptors | Inline metadata children | Exact reciprocal owner field |
|---|---|---|---|
| ExternalDataSource | `tables`, `cubes` | `functions` | — |
| Table | — | `tableFields`, forms, commands, templates | `parentDataSource` |
| Cube | `dimensionTables` | `dimensions`, `resources`, forms, commands, templates | `parentDataSource` |
| DimensionTable | — | `fields`, forms, commands, templates | `parentCube` |

Installed writer bytecode can be inspected with the bundled JDK `javap -p -c`:

* `com._1c.g5.v8.dt.internal.md.naming.MdTopObjectFqnGeneratorDelegate`,
  `generateNamedExternalPropertyFqnInternal`: exact branches for external
  source Table/Cube and Cube DimensionTable append the class segment and
  local name to the actual owner's FQN. Cube/DimensionTable are not
  interchangeable with generic Table children.
* `com._1c.g5.v8.dt.ide.QualifiedNameFilePathConverter`, `getFilePath(String)`:
  explicit Table/Cube and DimensionTable cases map these FQNs to
  `src/ExternalDataSources/<S>/Tables/<T>/<T>.mdo`,
  `src/ExternalDataSources/<S>/Cubes/<C>/<C>.mdo`, and
  `src/ExternalDataSources/<S>/Cubes/<C>/DimensionTables/<D>/<D>.mdo`.
  The inverse `getFqn(String)` also explicitly recognizes these collections.
* `MdCachedScopeCrossReferenceSerializer.getUnconvertedLinkText` obtains
  qualified names from the installed name provider for resolved BM objects.
  `MdType.xcore` establishes Cube producedTypes tags (manager, list, record
  manager/set/record/key and dimension-tables manager) and DimensionTable
  producedTypes tags (ref/list/object/manager). Native XML categories and
  names independently match the existing `ibcmd-schema` EDS catalog.

This proves paths, owner links, and model feature names, not every serialized
XML default and value. In particular Designer Dimension contains
`FillFromFillingValue=false` and nil `FillValue` in all three observed fixture
dimensions, but the EDT Dimension metamodel lacks these fields. Treat only
the witnessed neutral values as candidates for defaults after installed
round-trip proof; never drop a nondefault value. `Function` has a boolean
`returnValue`, typed `type`, and `expressionInDataSource`. Cube/DimensionTable
also carry reference/type/value/localization fields needing actual writer
omission/order validation.

The retained F autonomy and recent lab search did not locate nested EDS
authentic `.mdo` files. The pinned upstream `Segate-ekb/morph1c` repository
revision `962eedddd14493a914bae11f11667951de0f23a7` (still its default branch
head when checked) has a complete 5688-entry tree inventory; its relevant
fixture paths are three simple ExternalDataSource Designer roots and three
matching EDT roots only. No Cube or DimensionTable fixture. The pinned
`1c-fixtures` repository supplies native XML for nested EDS, not an independent
nested EDT project.

## Exact scoped vendor adaptation proposal (not yet authorized)

Retain the existing typed IR, closed reader, same-format rebuild and full
inventory accounting. A host-only raw sidecar would bypass the typed IR's
semantic digest and mandatory preflight; it would duplicate a working typed
Table codec and risk false success. It is therefore not a valid replacement.

The proposed **first compact descriptor-only** change, after installed EDT
witness and explicit maintainer approval, is limited to these paths relative to
`crates/ibcmd-edt/vendor/morph1c`:

* `crates/core/src/spec/metadata/external_data_source.rs` — add typed Cube
  and Function child slots, without changing existing Table mapping.
* New typed specs `crates/core/src/spec/metadata/external_data_source_cube.rs`,
  `external_data_source_cube_dimension_table.rs`,
  `external_data_source_cube_dimension_table_field.rs`,
  `external_data_source_cube_dimension.rs`, `external_data_source_cube_resource.rs`,
  `external_data_source_function.rs` in that same directory. Reuse Table Field
  field specs where identical, generic Value/Type/Characteristics/LinkByType
  codecs, and installed producedTypes plus exact native category order.
  Auto-generated module/registry lists mean no build.rs or mod.rs edits.
* `crates/formats/designer/src/metadata/external_data_source.rs` and
  `crates/formats/edt/src/metadata/external_data_source.rs` — bind Cube,
  DimensionTable, inline Dimension/Resource/Function/Field and exact
  parentDataSource/parentCube; reuse the typed descriptor framing.
* `crates/formats-xml/src/projection.rs` and `crates/formats-xml/src/children.rs`
  — add an explicit owner-bound dotted-ref-prefix method with the existing
  default unchanged. Cube's standalone map needs the complete
  `ExternalDataSource.<S>.Cube.<C>.DimensionTable.` prefix, not the present
  generic `<ParentEntity>.<ParentName>.<Child>.` formula. No suffix matching,
  loss allowance or ambient guessing; bind owner context from validated path.
* `crates/pipeline/src/table_ref_read.rs` — extend its existing attach/write
  calls to the closed three-descriptor graph. Match exact declared name, kind,
  UUID, owner path and reciprocal references; census every declared standalone
  child and reject undeclared/duplicate/escaped/dangling descriptors. Preserve
  typed child order. Existing `with_produced_name_prefix` supports `<S>` and
  `<S>.<C>`; no change to the generic produced-type codec is initially needed.

No existing approval covers these behaviors. Once reviewed, update only the
corresponding `LOCAL-FILES.json` entries and `docs/morph1c-local-adaptations.md`
with the exact new patch commit and hashes, preserving `UPSTREAM-FILES.json`
and the upstream revision. If the authentic oracle reveals a need to touch
another vendor file or broaden behavior, obtain specific additional approval.

Owned host follow-up can use the existing `ibcmd-schema::external_data_source_children`
routes: `crates/ibcmd-xml/src/metadata/common.rs` currently lacks Cube's bare
DimensionTable membership; `crates/ibcmd-edt/src/codec.rs::canonical_inventory_with_policy`
currently recognizes sibling `Table` but not Cube/DimensionTable. Extend only
these exact native graph relations (and nested forms/templates when witnessed),
not the general metadata-file heuristic. This complements the vendor changes;
it cannot fix the earlier vendor preflight refusal alone.

## Retest sequence and remaining permission

No new laboratory workspace was created. After regaining the F reserve, use
the existing `scripts/edt-lab/oracle.py prepare` flow for the two compact native
trees, separate new F run directories, `--runtime 8.3.27` / `8.5.1`, explicit
`--source-version 2.20` / `2.21`, `--native-tool-version` exact builds,
`--edt-version 2025.2.3 --edt-build 2025.2.3.30`, `--heap-gib 4`, and existing
lab lock. The verified launcher invokes `1cedtcli.exe -data <new workspace>
-timeout <seconds> -nl en_US -vmargs -Xmx4g -command import --version <runtime>
--configuration-files <frozen native XML> --project-name OracleConfiguration
--build true`, then native EDT `export` and `validate`. Preserve actual `.mdo`
and all logs, source and tree hashes; never update installation or source.

The project payload is tiny, but workspace cache use has not been independently
measured for this exact compact input. Previous installed EDT BSP preparation
had ~183 MB of source project files excluding workspace caches. Reserve several
GiB (e.g. 3 GiB above the existing 15 GiB F safety floor) before starting even
one sequential compact run; the current ~15 GiB free is insufficient. Do not
move research to another drive without permission.

Tests first: positive both profiles, every root/standalone/inline identity,
native complete XML → authentic EDT → XML and generated EDT → authentic
export, provenance-free both directions, exact nondefault/reference/type/
producedTypes map. Negative wrong owner prefix/path/kind/UUID, missing/extra/
duplicate descriptor, unknown property, nondefault unrepresented field,
malformed type/default, and no output on refusal. Only after the full compact
gate, extend clean-room coverage for Table/Cube/DimensionTable Forms,
Commands, Templates, modules and Help; the descriptor-only scope is not proof
of unrestricted EDT conversion or all #817 capabilities.
