# Maintained morph1c adaptations

## Extended tooltip behavior when the main server is unavailable

The approved scope on 2026-12-19 starts at `72f59bf36` and retains upstream
`962eedddd14493a914bae11f11667951de0f23a7`. Within
`crates/formats-xml/src/form/`, it covers `tables/mod.rs`,
`tables/button_decoration.rs`, `read/edt_controls.rs`,
`read/designer_controls.rs`, `write/tooltip.rs` and
`write/designer_controls.rs`. Only those six file digests change.

The tooltip carries an explicit `MakeDisable` on both XML projections.
The spelling `onMainServerUnavalableBehavior` follows the EDT schema.
Omitting the field keeps it absent. Unknown enum values still fail.
The button projection and CF storage rules are unchanged.
`cargo test --locked -p ibcmd-edt --test tooltip_server_behavior`
checks both directions and the rejection cases. Native order relative to
tooltip events has no independent fixture yet.

## Reversible linkByType payloads (#1162)

The user explicitly requested completing #1162 on 2026-12-16. The adaptation
is based on `f282e5d1f`, with the same pinned upstream snapshot
`962eedddd14493a914bae11f11667951de0f23a7` referenced by the issue.
Its sole vendor source path is `crates/formats-xml/src/link_by_type.rs`.
Only that path's `LOCAL-FILES.json` hash is refreshed.

The reader checks that packing and splitting reproduce the original path
and link item before accepting a string value. Ambiguous source paths are
rejected with the complete original path. The writer rejects noncanonical
payloads that would otherwise change on a read/write cycle. The existing
canonical representation, including nonzero link items, is retained.

Regression tests in `crates/ibcmd-edt/tests/link_by_type.rs` exercise both
metadata projections, writes without source extensions, valid link items
0 and 2, required Designer link items, and whole-tree conversion refusal.
This scope adds no permission for other vendor changes.

This document records the exact local patch scope approved by the maintainer for [PR #522](https://github.com/Untru/ibcmd-rs/pull/522). It is a historical approval record, not permission for future vendor changes.

## Approved scope

- Source baseline: `1688c73b9bef00df31aa87aa0f259a1133fc3624`.
- Reviewed source snapshot: `e2ef236ade9b5e2a7d291ab39b241c036904a4be`.
- Retain exactly 19 Rust paths (18 changed and one added), their 19 corresponding `LOCAL-FILES.json` records and the seven adaptation notes below.
- The other 659 manifest records are unchanged. Inherited manifest mismatches and unlisted files are outside this approval; no blanket refresh or cleanup is authorized. Five of the changed source paths already had inconsistent manifest hashes in the baseline; these are part of the same 19 paths, not additional approved changes.
- No production source or manifest content changes are made by this policy record. Upstream provenance remains in the pinned vendor metadata.

The source snapshot and hashes define the approved behavior. Any new path or semantic change requires fresh explicit maintainer approval, semantic review, positive and rejection tests, and updates confined to the corresponding manifest records and adaptation notes. Passing tests or an existing adaptation alone do not grant approval.

## Source files

Paths are relative to `crates/ibcmd-edt/vendor/morph1c`.

| Path | Approved SHA-256 | Source PRs |
| --- | --- | --- |
| crates/core/src/ir/form/body.rs | 771c0abb0265aaacc1e49ea8a4bf9363514bd3269815904461c7b70d669f36e9 | #504, #507 |
| crates/core/src/ir/form/dcs.rs | c3d6af468525fedeb9fcd6f80ea53d68003d9de8e81f8bbb81ac086af1f7f466 | #504, #507 |
| crates/core/src/ir/mod.rs | 9f9fffbab06af9cdcac43127bdd49a93005cee340a4f4766f5ef101b678e94ba | #504, #507, #514 |
| crates/formats-xml/src/form/dcss/form_settings.rs | 4c4a493e51dd3e123e3d34bbfb150029dd9cf65f767778adea2d663e332e06c6 | #504, #507 |
| crates/formats-xml/src/form/dcss/list_settings.rs | bd0cd4258d74f1f2f657fae3308d33fbc4604c89875c5b08c6413f9a323e924f | #504, #507 |
| crates/formats-xml/src/form/mod.rs | b911e89522fb6bba311175a02c14cdc46ec20a772d6e29a3e7c07884ef122eec | #504, #507 |
| crates/formats-xml/src/form/read/dcs_settings.rs | 04dbaf6dc84020ba0b70cc47828532b3f8e46584c74b5b0ae62dafc6b585df7c | #504, #507 |
| crates/formats-xml/src/form/read/mod.rs | 7d24fe63f0b24c0c8081463e9e9adf743af8011100546069d8965456edb0caaf | #504, #507 |
| crates/formats-xml/src/form/write/designer_dcs.rs | bf4b316fbbb4f5940f7493bc0bcc08ef36e825b17aa06e49898e137f915ac850 | #504, #507 |
| crates/formats-xml/src/form/write/edt.rs | a3e80128a8b7ec70c9c02c0091d80f7e965f17064d270cdb9b228e343351c899 | #504, #507 |
| crates/pipeline/src/config_interface_read.rs | 2356c76be3aa27eecb65f7d3903c070924250f7f715ce824f92ef0584d1653a1 | #504 |
| crates/pipeline/src/dcs_read.rs | 8d3470d1a71f2f6a3efade855bfa2ab11280f66e0f160d0f91bcb6c3ed5700c5 | #504, #507 |
| crates/pipeline/src/ext_read.rs | e4d2333feb9d209646d4efcd7a865ff17dc1331bcace7f9d9eb61281d981a0ba | #514 |
| crates/pipeline/src/ext_read/parent_distribution.rs | 531692403564616ad480953a7cb25ba541f2e92db142d48d4502ee43b274b762 | #514 |
| crates/pipeline/src/form_read.rs | c18ab9b37f943992349c566c7759ecda1bb02742e92616e285ee23fda7dbde53 | #504, #507 |
| crates/pipeline/src/form_write.rs | 8968fe171bc5073fb4a036c7f836e831e369507de0f85a083b7d18f6f0ed1ab2 | #504, #507 |
| crates/pipeline/src/lib.rs | 461d5441ee463e1b0073cc8ec6fce7b8edbb8f88760c1c1435328d6465e4d81e | #504, #507 |
| crates/pipeline/src/module_read.rs | 5731a29355a9a4ef6e707112cc8e81c50ee3a77e20472be580c99acd390b7abf | #504 |
| crates/pipeline/src/sdk_body_projection.rs | 0ac643feea8c1ee9cfff2008519508e32fad4d24a89815580b2d5e4c7a1b4fa9 | #504, #507 |

## Existing adaptation notes

- EDT 2026.1 Configuration.distr reads as the root ParentConfigurations.bin in the .distr item order and is written back as .distr; only the witnessed supplier shapes, canonical UUID identifiers and item modes are accepted
- Witnessed client-interface direct panel versus group shape and ordered declared panel subsets are typed; exact installed EDT LF framing is retained separately from semantic data, with full byte guards and legacy CRLF behavior preserved
- Witnessed current EDT LF form framing is a source-only lexical facet; declaration-bound verbatim text retains explicit carriage-return edits while legacy CRLF defaults and native envelope validation remain unchanged
- Witnessed current EDT ListSettings.dcss LF framing is a source-only lexical facet with verbatim typed text; legacy CRLF emission, semantic emptiness and native empty ListSettings self-closing spelling remain unchanged
- Witnessed current EDT ConditionalAppearance.dcssca LF framing uses an explicit framed API and a source-only FormBody facet; legacy CRLF API/defaults, complete ordered typed accounting and empty-sidecar omission remain unchanged
- Source-bound pure-LF empty Russian form-module region scaffolds use native CRLF framing only after complete current syntax revalidation; generic BSL text, current raw semantic identity, same-format bytes, provenance and unknown/executable text remain unchanged
- Witnessed current EDT DCS element-only structural LF becomes canonical CRLF with a source-only owner facet restoring same-EDT output; mixed content, CDATA, xml:space scopes and leaf values remain exact and mixed eligible source separators fail closed

## Verification and limits

The retained source changes and corresponding manifest hashes were reviewed independently. Their positive/rejection cases are covered by the existing workspace suites and the integration gates. This records permission for the code location and exact patch scope; it does not establish new native acceptance or authorize data-bearing fixtures. The general no-edit rule remains in force outside this scope.

## Additional approved scope: PR #766 (2026-12-02)

The maintainer explicitly approved the two adaptations below on 2026-12-02.
This is limited to the behavior and source paths of commits
[`cd6e138d`](https://github.com/Untru/ibcmd-rs/pull/766/commits/cd6e138d04cadf78756415372a841f49bc89e790)
and [`0da6401b`](https://github.com/Untru/ibcmd-rs/pull/766/commits/0da6401b127d34c57c83c3442085c5f55ff2d299),
as integrated at PR head `1ae2d4aadefed0c5edf49b7b34726305b0ddddfe`.
The upstream vendor baseline and all other manifest records remain unchanged.

| Path (relative to vendor/morph1c) | Approved SHA-256 |
| --- | --- |
| crates/core/src/spec/metadata/exchange_plan.rs | 4be0f89ac6ce09aa0f503afd8abebf82756db41aac0a8e31c0069b209e961ea4 |
| crates/pipeline/src/ext_read/parent_distribution.rs | 39896dbed7750f859360f0ea7d0a1d84ee9dbd0a7101b8220ae237ef6c76ca1c |

- ExchangePlan accepts the witnessed ordered seven-attribute block without
  `ExchangeDate` as well as the original ordered eight-attribute block.
  Other nonempty counts, names and orders remain rejected; the pre-existing
  absent-block behavior is unchanged.
- EDT 2026.2.2.21 may omit `used="true"` on every distribution item.
  Both that spelling and the prior explicit spelling map to identical
  Designer supplier-list bytes; mixed spellings, false and unknown values
  remain rejected. EDT output uses the prior canonical explicit spelling.

Evidence: [Windows BSP oracle](edt/358-windows-bsp.md) documents the earlier
ExchangePlan blocker; the [PR #766 follow-up](https://github.com/Untru/ibcmd-rs/pull/766)
records the later EDT 2026.2.2.21 witness. The host-side
`exchange_plan_standard_attributes` and `parent_distribution` tests
exercise synthetic positive and rejection controls. These are scoped compatibility adaptations under #773, not a claim
of complete BSP conversion or closure of that follow-up.

## Additional approved scope: PR #942 (2026-12-07)

The maintainer explicitly approved the three Configuration metadata adaptations below on 2026-12-07 for `8.3.27` (XML `2.20`), `8.5.1` (XML `2.21`), and `EDT 2025.2.3+30` parity ([PR #942](https://github.com/Untru/ibcmd-rs/pull/942)).
The upstream vendor baseline and all other manifest records remain unchanged.

| Path (relative to vendor/morph1c) | Approved SHA-256 |
| --- | --- |
| crates/core/src/spec/metadata/configuration.rs | 978004578b8b7886108b79350f2448ab730c66da607f643d9a8ae297c9c65e16 |
| crates/formats/designer/src/metadata/configuration.rs | 8f660c47c47da90dcc215f217edb4d5e6d3564e5a83d569a275bad21760e35db |
| crates/formats/edt/src/metadata/configuration.rs | edb215eea199e0997b309c965d4f6f822844ba2544d1fac7c8c3ad8e59fdd53b |

- `Configuration` `F_CONTENT` uses `ValueKind::List` with `Codec::RefList` (`DesignerItem` in Designer XML and repeated `<content>` elements in EDT `Configuration.mdo`, placed after `reportsVariantsStorage` and before `defaultReportForm`).
- `F_DATA_LOCK_CONTROL_MODE` and `F_OBJECT_AUTONUMERATION_MODE` use the authentic EDT implicit defaults (`Automatic` and `AutoFree`), omitting those tags in `Configuration.mdo` when equal to default and restoring them on `EDT -> XML`.
- Positive and rejection coverage is enforced by `ibcmd-edt` unit/integration tests and `tests/legacy_compat81_parity.rs` (`configuration_content_lock_mode_and_autonumeration_round_trip_8327_and_851`).

## Additional approved scope: current-EDT 2026.2 sparse writer (2026-12-09, PoC)

The repository owner explicitly requested finishing a real ЗУП (ЗУП КОРП 3.1.38.92,
runtime 8.3.27) EDT-project conversion; the pinned 2025.2.3+30 model refused the
project's current-writer shapes. This scope is approved for the local PoC and is
**not** an upstream merge approval: an upstream contribution needs the maintainer's
explicit approval of this exact path/behavior/commit scope, as required above.
The upstream vendor baseline and all other manifest records remain unchanged.

Changed source paths are listed together with their approved SHA-256 in
`LOCAL-FILES.json`. Behaviour (all closed, fail-closed rules):

- `FieldSpec::read_default` (+ engine read fallback): a writer may omit a
  default-valued field that the write shape still emits explicitly. Used for the
  witnessed omission of `minValue`/`maxValue`/`fillValue` (Undefined) on
  attribute/resource/constant/CommonAttribute/ExternalDataSourceTableField kinds
  and for the default `levelCount` (Int 2, DesignerView default) — older writers
  keep their byte-identical dense output.
- Current-EDT standard-attribute leaves: witnessed `format`/`editFormat`
  (localized) on Catalog standard attributes, sparse `ReqValue`/
  `ConstValueUndef` leaves, and plural `<items>` with unprefixed `xsi:type` in
  DCS list settings; `FilterItemGroup.userSettingPresentation` added to the typed
  DCS model.
- Current-EDT sidecar framing: LF `HomePageWorkArea.hpwa` and bare-LF help pages
  keep their source framing for the self-check while Designer output is
  regenerated canonically; repeated `<top>` regions in
  `ClientApplicationInterface.cai` are modelled as an ordered list (witnessed
  ZUP two-top form and installed-EDT 2026.2.2 Designer export).
- `standardTabularSections` are matched to their declared section names (the
  2026.2 writer emits the fixed set in a different physical order; witnessed ZUP
  `Начисления`).
- `Planner` type id maps to Designer `pl:Planner` with the witnessed inline
  namespace; the `PlannerField` event catalog accepts the witnessed
  `BeforeStartEdit` event.

Remaining known gap: current-EDT control `extInfo` models for rare control kinds
(CalendarField, ChartField, FlowchartField, FormattedDocumentField, HtmlField,
PeriodField, PlannerField, PDFDocumentField, ProgressBarField, TextDocumentField,
SpreadsheetDocumentField, TrackBarField, ImageField) and the planner settings
sidecar (`PlannerSettings.pnrs`) are not yet modelled; those controls still fail
closed. They are outside this approved scope and require a separate change.

## Additional approved scope: current-EDT forms/planner/body framing (2026-12-09/10, PoC)

The repository owner asked to finish the real ЗУП conversion ("добивай"). The
exact committed adaptation paths and SHA-256 values are recorded in
`LOCAL-FILES.json` (45 refreshed entries and 3 added files at the time of
writing). This remains a local PoC scope; an upstream merge needs the
maintainer's explicit approval of the exact paths, behaviour and commit scope.
Behaviour is closed (unknown node/attribute/value → typed error):

- Current-EDT control `extInfo` model completion for 18 rare control/family
  kinds (CalendarField `maxHeight`, ProgressBarField `borderColor`,
  PlannerField drag/hyperlink fields, InputField/LabelField auto-font ref 0,
  SysEnum `ComparisonType`, Button `core:TypeDescriptionValue`, DCS
  `inputParameters`, empty `StructureItemGroup`, `xmlns:core_1` binding and the
  witnessed unbound `core` prefix, FormField without `<type>`, zero-width and
  empty-extInfo handling), each matched against the installed-EDT 2026.2.2
  Designer reference.
- Typed planner-settings sidecar: new `ir/form/planner.rs` and
  `formats-xml/form/planner.rs` model the EDT `PlannerSettings.pnrs` and the
  Designer `<Settings xsi:type="pl:Planner">` block, with pipeline attach/emit,
  `form:PlannerExtInfo` marker and typed sidecar comparison; 6/6 witnessed ZUP
  pairs round-trip byte-for-byte.
- Body accounting/framing for the ZUP project: NFC path matching for macOS NFD
  source names, source-only LF facets for DCS-template, TextDocument,
  HTMLDocument-manifest, ConditionalAppearance and GraphicalScheme bodies,
  Designer BSL line endings, typed-semantic accounting for form bodies and
  list-settings sidecars, and orphan-module retention; `convert` of the ZUP
  project now completes (exit 0).
- One new dependency: `unicode-normalization = "0.1"` for the NFC path match. The
  package was already present transitively in the dependency graph
  (stringprep/ibcmd-postgres), so no new package or version enters the SBOM.

## EDT sparse metadata and business process row parameters (#1112, #1118)

Approved scope for #1123 on 2026-12-14, based on the pinned upstream snapshot
and the changes through dcac7b4dc. The patch is limited to the eight files
below under `crates/ibcmd-edt/vendor/morph1c/crates/`. Their content hashes
are in `LOCAL-FILES.json`. The upstream revision and licence are unchanged.

- `core/src/spec/metadata/configuration.rs` and
  `formats/edt/src/metadata/configuration.rs` expose the existing
  DefaultSearchForm reference on the EDT side.
- `core/src/spec/metadata/business_process_tabular_section_attribute.rs`
  and `formats/{edt,designer}/src/metadata/business_process.rs` use the
  existing typed choice-parameter list for row attributes. The root
  attribute mapping is unchanged.
- `formats-xml/src/characteristics.rs` assigns the metadata writer's unset
  marker to omitted objectField and valueField. Explicit zeroes and paths
  remain distinct. Key and type fields remain required.
- `core/src/spec/metadata/data_processor_tabular_section.rs` and
  `formats/edt/src/metadata/data_processor.rs` accept the implicit and
  explicit undefined section default. The host rejects a non-default value
  before publication because no corresponding Designer section property
  was established. Column defaults are handled independently.

Nested predefined folders with explicit empty types are a separate control.
That sample already converted on the previous build. No predefined codec or
Designer section layout was changed. See `tools/coverage/report-reproduction.md`
and `crates/ibcmd-edt/tests/edt_sparse_preflight_fixes.rs` for reproduction.

## Business process attribute choices, nested CCT predefined folders, and TextDocField borderColor (#1198, #1200, #1218)

Approved scope for #1198, #1200, and #1218 on 2026-12-16, extending the pinned
upstream snapshot. The patch updates the six files below under
`crates/ibcmd-edt/vendor/morph1c/crates/`, with updated hashes recorded in
`LOCAL-FILES.json`. The upstream revision and licence are unchanged.

- `core/src/spec/metadata/business_process_attribute.rs` and
  `formats/{edt,designer}/src/metadata/business_process.rs` wire the existing
  typed `ChoiceParameters` codec for top-level `BusinessProcess.Attribute`,
  mirroring the row-attribute mapping from #1112.
- `formats-xml/src/predefined_cct.rs` accepts omitted `<type>` on folder nodes
  (`<isFolder>true</isFolder>`) at both root `<items>` and nested `<content>`
  levels while keeping `<type>` required on leaf items; Designer emission
  continues to write `<Type/>`.
- `core/src/spec/forms/controls/form_field/specs.rs` and
  `formats-xml/src/form/tables/field/document_picture.rs` expose `borderColor`
  (`BorderColor`) on `TextDocFieldExtInfo` using the shared `F_EXT_BORDER_COLOR`
  slot already present in the Designer pooled and native order tables.

## Pure-LF EDT sidecars for CommandInterface.cmi and MobileApplicationContent.scc (#1257)

Approved scope for #1257 on 2026-12-17, extending the pinned upstream snapshot.
The patch updates two files under `crates/ibcmd-edt/vendor/morph1c/crates/`,
with refreshed hashes in `LOCAL-FILES.json`:

- `pipeline/src/config_interface_read.rs` (`read_config_cmi`) and
  `pipeline/src/standalone_content_read.rs` (`attach_standalone_content`) accept
  pure-LF (`\n` with no `\r`) EDT sidecars checked out via `.gitattributes` by
  re-applying pure-LF framing to the round-trip self-check bytes, matching the
  existing `read_hpwa` pattern. Mixed CRLF/LF, BOM, and unmodelled markup remain
  strictly rejected.

## Form blackAndWhiteView and Button/Addition/AutoCommandBar toolTip (#1261)

Approved scope for #1261 on 2026-12-17, extending the pinned upstream snapshot.
The patch updates 13 form-spec/codec files under
`crates/ibcmd-edt/vendor/morph1c/crates/`, with refreshed hashes in
`LOCAL-FILES.json`:

- `core/src/spec/forms/controls/form_field/{consts,specs}.rs`,
  `formats-xml/src/form/tables/field/document_picture.rs`, and
  `formats-xml/src/form/tables/des_order.rs` expose `blackAndWhiteView`
  (`BlackAndWhiteView`, symmetric Bool) on `SpreadSheetDocFieldExtInfo` right
  before `protection` (`Protection`), verified against native `ibcmd 8.3.27.2214`.
- `core/src/spec/forms/controls/button.rs`,
  `formats-xml/src/form/tables/button_decoration.rs`, and
  `formats-xml/src/form/tables/des_order.rs` wire symmetric localized `toolTip`
  (`ToolTip`) on `Button` right before `toolTipRepresentation`.
- `formats-xml/src/form/{read,write}/edt_controls.rs` wire `toolTip` on
  standalone `form:Addition` items using the existing `F_ADDITION_TOOL_TIP`
  field already supported by table-owned additions and the Designer codec.
- `core/src/ir/form/items.rs` and `formats-xml/src/form/{read,write}/{edt,designer}.rs`
  wire localized `toolTip` (`ToolTip`) on `AutoCommandBar`, verified against
  native `ibcmd 8.3.27.2214`.

## ExtendedTooltip toolTip, HomePageWorkArea OneColumn default, and empty ordinary form bodies (#1279, #1295)

Approved scope for #1279 and #1295 on 2026-12-17, extending the pinned upstream
snapshot. The patch updates nine files under `crates/ibcmd-edt/vendor/morph1c/crates/`,
with refreshed hashes in `LOCAL-FILES.json`:

- `formats-xml/src/form/tables/button_decoration.rs`,
  `formats-xml/src/form/{read,write}/{edt_controls,designer_controls}.rs`,
  `formats-xml/src/form/write/tooltip.rs`, and
  `formats-xml/src/form/write/native_order.rs` wire localized `toolTip`
  (`ToolTip`, symmetric) on `ExtendedTooltip` (`TOOLTIP_BODY` via existing
  `label_decoration::F_TOOL_TIP`), emitted between `Title` and
  `GroupHorizontalAlign` in Designer XML (verified against native `ibcmd 8.3.27.2214`)
  and between `title` and `formatted`/`type` in EDT. Unknown children inside
  `<extendedTooltip>` / `<ExtendedTooltip>` remain rejected.
- `pipeline/src/config_interface_read.rs` supports the implicit EDT default
  `OneColumn` template when `<workingAreaTemplate>` is omitted in
  `HomePageWorkArea.hpwa`, mapping symmetrically to Designer `<WorkingAreaTemplate>OneColumn</WorkingAreaTemplate>`
  with a single `<Column>` element (and self-closing empty columns matching native
  8.3.27.2214). Explicit EDT default `OneColumn`, unknown template names, extra
  columns on `OneColumn`, and mixed EOL remain rejected.
- `pipeline/src/form_read.rs` (`read_ordinary_body`) and
  `pipeline/src/form_write.rs` accept 0-byte regular ordinary form body files
  (`Form.oform` / `Ext/Form.bin`) while keeping non-regular paths (directories,
  symlinks) and managed-form/module conflicts rejected.

Positive and rejection coverage lives in `crates/ibcmd-edt/tests/v009_edt_fixes.rs`,
`crates/ibcmd-edt/tests/root_bodies.rs`, and `crates/ibcmd-edt/tests/directory.rs`.

## Pure-LF Flowchart/Chart sidecars, empty open/close ListSettings groups, and CheckBoxField extInfo font (#1303, #1320)

Approved scope for #1303 and #1320 on 2026-12-19, extending the pinned upstream
snapshot. The patch updates six files under `crates/ibcmd-edt/vendor/morph1c/crates/`,
with refreshed hashes in `LOCAL-FILES.json`:

- `pipeline/src/flowchart_read.rs` and `pipeline/src/graph_template_read.rs`
  accept pure-LF (`\n`, no `\r`, no BOM) EDT `Flowchart.scheme` and
  GraphicalSchema `Template.scheme` sidecars (e.g. checked out with
  `.gitattributes`), canonicalizing structural LF to CRLF while keeping
  text-node LF intact and re-applying pure-LF framing to the §1.0 read
  self-check. Mixed CRLF/LF, bare CR, and UTF-8 BOM remain strictly rejected.
- `formats-xml/src/form/chart/edt.rs` (`read_chart_sidecar`) accepts pure-LF
  EDT `Chart.chart` and `GanttChart.chart` sidecars alongside pure-CRLF while
  rejecting mixed CRLF/LF, bare CR, single-line without EOL, and UTF-8 BOM.
- `formats-xml/src/form/read/dcs_settings.rs` (`read_dcs_settings_group`)
  claims whitespace-only `#text` nodes inside empty open/close DCS settings
  group elements (`<filter>`, `<order>`, `<conditionalAppearance>`) in
  `ListSettings.dcss` / Designer `<ListSettings>`, while keeping non-whitespace
  text and unknown child elements strictly rejected.
- `formats-xml/src/form/tables/catalog.rs` (`field_kind_carries_font`) and
  `formats-xml/src/form/write/edt_controls.rs` (`edt_ext_info_ref`) wire
  symmetric `font` / `Font` support on `CheckBoxField` (`form:CheckBoxFieldExtInfo`),
  emitted right before `editFormat` / `EditFormat` in both EDT and Designer XML
  (matching `native_order.rs`). Non-font field kinds remain rejected.

Positive and rejection coverage lives in `crates/ibcmd-edt/tests/v010_edt_fixes.rs`.
