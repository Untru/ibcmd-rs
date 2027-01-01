# Managed form slots on 8.5.1.1621 and 8.5.4.2145

The two synthetic sweeps each have 4,943 coverage rows and 1,660 control/property pairs.
The importer keeps 4,777 and 4,779 isolated rows respectively. Expanding the checked-in deltas
reproduces all 1,581 and 1,583 supplied properties, including their defaults and replacements.
The first delta changes or adds 354 entries and removes 30. The second adds two TextColor entries.
Of the shared path sets, 1,293 stayed fixed and 199 gained members. None moved.
Use each record's revision and length before applying offsets. Counted entries, optional
prefixes and services shift physical positions. The two XML dialects share scalar codes.

## Decisions on the 148 differences

[Decisions by comparison line](form-slot-decisions.csv) follow differences.csv against
55e318ebf. Coordinates use zero-based indices on the measured control. Codes follow path order.

* 132 rows extend the paired observations. Each build adds OnRowHover on 18 field kinds,
  Full on 17 and DontShow on 16. It also adds nine TimeChoiceMode spellings, Picture for the
  check box tumbler, ShowOnHover for spreadsheet actions, List for mobile tables and
  AutoForSingle and ForAll for table hyperlinks. Button behavior code 1 exports MakeDisable.
  Only 0 omits it. The paired table had grouped both codes under omission.
* Six rows extend the older templates. Both bars accept HorizontalIfPossible at 2 and
  Button.PictureLocation accepts Bottom at 4 on both builds.
* Six Button.Type results came from a probe that inserted a second Type ahead of UsualButton
  (form_oracle.py lines 737 and 1114). A single Type changes both [4] and [46] and survives export.
* One picture result differs from 8.5.1.1150. Its unbound InputField probe produced no change.
  The 8.5.1.1621 rest oracle also uses the unbound template and records an active [39][62].
  Both current sweeps store Refresh and AddListItem at member 8 of that 20-member block.
  Binding alone cannot explain the discrepancy. The precise build boundary remains unknown.
* Three differences agree with raw-85x E16. PictureField uses 12/26 then 14/26 and
  PictureDecoration uses 6/15 then 8/15. The newer decoration keeps [18][14] black.
  On 2.21 PictureColor sets both values and TextColor appears first in the export.
  An 8.5.1 reader uses the newer decoration's black value for both. On 2.22 PictureColor
  disappears and only the field mirrors TextColor to its last member.

## Refusals, joint changes and limits

The historical writer logs contain 83 and 583 refusals. 661 map to isolated entries.
Four more are joint CellHyperlink cases on PeriodField (both), GanttChartField and
DendrogramField (2.22). One is ColumnGroup.HeaderDataPath with an attribute on 2.22.
The matrix covers these routes. No replay was run, so the remaining failure count is unknown.
Separately, XDTO refused Table.RowActionsShowType=ShowAlways on both builds. Neither has a body.

The sweeps exclude 142 and 138 confounded rows, 23 and 25 unresolved rows and one XDTO
refusal each. The following account for all 79 and 77 pairs outside the two isolated tables.

* DataPath on 22 controls, 20 FooterDataPath bindings, Page and UsualGroup TitleDataPath,
  ColumnGroup.HeaderDataPath, Button.CommandName, Form.DetailsData, ReportResult and
  VariantAppearance depend on declarations. InputField has three relative paths,
  MultipleValueDataPath, MultipleValuePictureDataPath and MultipleValuePresentDataPath.
  The table binding can add a nil RowFilter.
* CellHyperlink on all 20 fields changes with representation Show and display Always.
  The isolated DontShow comparison holds Always fixed. DefaultButton changes with
  ButtonImportance Main. Form.CommandBarLocation and ShowCommandBar vary together.
* PictureColor on the two picture controls shares TextColor in 2.21. In 2.22 the four
  PictureColor inputs on each control leave the tree unchanged. TextColor is isolated there.

Six earlier entries have no corresponding pair in these sweeps. They are Button.CommandUniqueness,
UsualGroup.Representation and Table.HorizontalLines, VerticalLines, UseAlternationRowColor and
RowSelectionMode. The older measured codecs retain their scope. CheckBoxType Auto and InputField
AutoChoiceIncomplete auto, ChoiceFoldersAndItems Auto and QuickChoice auto are observed omissions.
Both modern tables have 187 numeric entries across 28 property names. None has enum
mappings. Only Button.PictureHeight and Table.MaxCardHeight are numeric additions in
the modern scalar rules. Their probes 1 and 2 establish numeric storage. Use the
unsigned 32-bit dimension codec in both directions and omit the control value 0.
The range endpoints are codec checks, outside the two native probes.

The matrix checks 3,369 existing 2.20 cases and 4,611 and 4,619 isolated modern cases plus joint
and rejection cases. It compares storage and ordered XML siblings, ignoring service identities and
namespace declarations. Isolated samples do not establish every combination of optional siblings.
No compilation, test run, corpus validation, bootstrap replay or full parity run is claimed.

## Native sibling census for the two modern builds

Each build contributed 5,360 and 12,376 Form.xml files. Count direct children of the
form, commands, controls and their services, including tables under Gantt charts.
Count a directed pair once per owner instance, regardless of intervening siblings.
Keep the two directions separate. Neither build had a reversed pair or a longer cycle.

| Per build | 2.21 | 2.22 |
|---|---:|---:|
| Owner instances | 1,623,101 | 1,623,101 |
| Observed owner types out of 39 | 35 | 35 |
| Observed owner/property combinations | 1,006 | 1,004 |
| Directly observed pairs | 15,858 | 15,803 |
| Pairs fixed by transitivity alone | 6,260 | 6,227 |
| Pairs still unordered out of 70,950 table pairs | 48,832 | 48,920 |
| Inversions in the previous insertion table | 55 | 55 |
| Missing property ranks in that table | 1 | 1 |
| Inversions or missing ranks in the revised table model | 0 | 0 |

The scan found 43 inverted pairs involving AutoEditMode across five field types.
The earlier rank crosses a preceding property on 2,973 fields in 856 forms and
8,562 fields in 2,269 forms per build. These are native sibling counts across all
layouts. The separate stored-body replay counted 2,974 fields in 857 forms on the
smaller tree and covered only 4,701 forms on the larger one. The one-field difference
is unresolved. InputField alone has 1,934 observations after MarkRequiredComplete,
701 before CellHyperlinkRepresentation and five before AutoWidthInTable.

The other inversions involve ChildrenAlign on Form, GroupVerticalAlign on Page,
Height on Popup, BehaviorOnHorizontalCompression on Table, MaxHeight on
ExtendedTooltip and the nested services on GanttChartField and PDFDocumentField.
ExtendedTooltip.Border lacked a rank. Only AutoCommandBar, ContextMenu and
PDFDocumentField have a total order over all their observed children.
DendrogramField, GeographicalSchemaField, PeriodField and PlannerField have no
instances. Their isolated probes remain the only evidence here.

The census scripts measure_form_order_85.py and audit_form_order_85.py produce a
pair ledger per build. Each row names both properties and records both counts.
Zero in both directions means unmeasured, even if transitivity fixes the order.
The comparison covers every rank, including services and options absent from both
trees. Existing tie order is not a native measurement. This is a table comparison,
without a compiled export or a new parity run.

The combined ordering test uses native_sibling_order.txt. Each section is one owner,
with * for identical chains on both builds. A line gives a chain of precedence,
without claiming adjacency. The 1,152 and 1,150 edges in the transitive reductions
preserve all measured pairs. For the four absent fields only the isolated sample
envelope is included. The test queues the union of the observed children and the
build's isolated properties on one element per owner and build. This checks insertion
order separately from the validity of combinations of values.
