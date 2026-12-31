# Form Oracle: Scenes for the Stage 2 Features (`#1622`, 2026-12-30)

The 136 features that stage 1 (`form-oracle-rest-20261230.md`) did not place (101 left for later, 26 marked transient, 9 not proven), measured through native `ibcmd.exe` inside small synthetic configurations ("scenes"). Each has a place in the form body or a verdict. The data also holds two properties of the phase 0 matrix that were measured again, `FormField.showInCard` and `ColumnGroupExtInfo.showInCard`: the matrix calls them unchanged, but `8.5` stores and exports them.

- **Tools:** `tools/form_oracle_scenes.py`, `tools/form_oracle_scenes_forms.py`, `tools/form_oracle_extension.py`, `tools/form_oracle_settings.py` (with `form_oracle_settings_shapes/`), `tools/form_oracle_cells.py`, run through `tools/form_oracle_rest.py` (offline tests: `tools/coverage/test_form_oracle_scenes*.py`, `test_form_oracle_extension.py`, `test_form_oracle_probes.py`; design: `openspec/changes/measure-form-scenes/`)
- **Data:** `crates/ibcmd-schema/data/form-oracle-scenes-<build>.json`, one merged report per build, one block per scene under `platforms[0].scenes`.

**Read this first:** most of these properties have no slot number. Many live in property bags and must be found by key (sections 3 and 6).

## 1. Builds

| Platform | XML | `ibcmd.exe` SHA-256 (prefix) | Records |
|---|---|---|---:|
| `8.3.27.2214` | `2.20` | `11c77778927faef8` | 93 |
| `8.5.1.1621` | `2.21` | `067a263a70f23dee` | 93 |
| `8.5.4.2145` | `2.22` | `a42c998bcae0afa5` | 93 |

A record is one property on one host, so there are more records than measured features. Some import evidence behind the `comment` and `interfaceType` verdicts is from `8.5.1.1664`, not `8.5.1.1621`.

**Do the builds agree?** Bag keys are the same in all three. `8.5.1` and `8.5.4` give the same statuses and verdicts, and their records differ in one place: the Gantt chart document inside the value has version `19` on `8.5.1` (and `8.3.27`) and `20` on `8.5.4`, whose export also has one more member, `intervalEditStep`.

`8.3.27` differs from `8.5.x`:

- All 11 records of the `cells` scene are `absent`: the bodies do not have those cells or panel records.
- `Table.complexSettingsViewMode` is `not_stored` there and `derived` on `8.5.x`.
- `GeographicalMapFieldExtInfo.borderColor`: one more changed member on `8.5.x`, `[39][7][3]`.
- `Form.mobileDeviceCommandBarContent`: the leading number of the record is `50` on `8.3.27` and `59` on `8.5.x`.
- `Form.conditionalAppearance`: the XML document stored inside the value differs. It is published decoded in `documents`; the container values carry a digest instead of the document.
- `CommandHandlerExtension.callType` and `FormExtensionCommandHandlerContainer.handlers`: the command record `[5][2]` starts with `9` on `8.3.27` and with `11` on `8.5.x`, which also adds two members `0,0` at its end. Handlers and codes are at the same places.
- The documents of the seven attribute settings (section 6) differ inside: record versions, colour or font shapes. Their keys and type uuids are the same.

## 2. Outcomes

The 136 features:

| Outcome | `8.5.1`, `8.5.4` | `8.3.27` |
|---|---:|---:|
| Measured: a key in a property bag (`measured_bag`) | 47 | 47 |
| Measured: only the enclosing record or list is named (`measured_container`) | 22 | 22 |
| Measured: a slot (`measured`) | 8 | 8 |
| Measured: a cell of a stored body that the export answers to (`measured_export`) | 7 | 0 |
| Measured: the place of a panel record (`measured_place`) | 2 | 0 |
| `not_stored` | 45 | 46 |
| `derived` | 2 | 1 |
| `no_xml` | 3 | 3 |
| Not in this build (`absent`) | 0 | 9 |
| **Total** | **136** | **136** |

With stage 1, all 326 properties in work have an answer:

- `8.5.x`: 276 measured (190 in stage 1, 86 here), 45 `not_stored`, 2 `derived`, 3 `no_xml`.
- `8.3.27`: 246 measured (169 and 77), 46 `not_stored`, 1 `derived`, 3 `no_xml`, and 30 that the build does not have (21 from stage 1, 9 here).

With the two matrix properties, the features measured here by scene on `8.5.x` are: `dynamic-list` 24, `forms` 15, `commands` 14, `cells` 11, `settings` 10, `values` 10, `extension` 4. On `8.3.27` the `cells` scene has none.

## 3. Property Bags

A bag stores only the properties present, so a property is identified by its key, not by its position. There are two kinds:

| Kind | Shape | Where | Notation in the data |
|---|---|---|---|
| name, value | a list `{0,<count>,"Name",<value>,...}` | member `[14]` of a dynamic list or value list attribute | `[14][1].QueryText` (`[1]` is the count) |
| number, value | `<count>,<key>,<value>,...` inline in a longer record, keys ascending | form root, count at `[18]`; table, count at `[54]` | `[54].5` (count at `[54]`, key 5) |

A value is a typed list such as `{"S",...}`, `{"N",...}`, `{"B",...}`, `{"#",...}`. The probe values are in `bagValuesByKey`: a wire value, or for a stored document (`ServerState`, `Filter`, `Order`, `Group`) the decoded difference. Key to property maps are in `bagKeyFeatures`, per scene and host. `Appearance` is in neither (section 6).

### Attribute (`[14]`)

| Name | Property |
|---|---|
| `AutoFillAvailableFields` | `DynamicListExtInfo.autoFillAvailableFields` |
| `AutoSaveUserSettings` | `DynamicListExtInfo.autoSaveUserSettings` |
| `DynamicalDataSelection` | `DynamicListExtInfo.dynamicDataRead` |
| `GetInvisibleFieldPresentations` | `DynamicListExtInfo.getInvisibleFieldPresentations` |
| `KeyFields` | `DynamicListExtInfo.keyField` |
| `KeyType` | `DynamicListExtInfo.keyType` |
| `MainTable` | `DynamicListExtInfo.mainTable` |
| `MainTableCategory` | `DynamicListExtInfo.mainTable` (written together with `MainTable`) |
| `ManualQuery` | `DynamicListExtInfo.customQuery` |
| `QueryText` | `DynamicListExtInfo.queryText` |
| `ServerState` | `DynamicListExtInfo.calculatedFields`, `.fields`, `.parameters` |
| `ElementType` | `ValueListExtInfo.itemValueType` (value list attribute) |

`ServerState` is base64: a few header bytes, then a `<UniversalListServerOnlyState>` XML document. The three properties are elements of that document; the header bytes are not decoded.

### Table (`[54]`), dynamic list table

| Key | Property (`DynamicListTableExtInfo.`) |
|---:|---|
| 5 | `autoRefresh` |
| 6 | `autoRefreshPeriod` |
| 7 | `period` |
| 8 | `choiceFoldersAndItems` |
| 9 | `restoreCurrentRow` |
| 10 | `topLevelParent` |
| 11 | `showRoot` |
| 12 | `allowRootChoice` |
| 14 | `updateOnDataChange` |
| 16 | `userSettingsGroup` |
| 20 | `allowGettingCurrentRowURL` |

The same bag holds `Table.viewMode` and `Table.rowFilter`, measured in stage 1: keys 3 and 13.

### Form root (`[18]`)

| Key | Form | Property |
|---:|---|---|
| 0 | catalog, chart of characteristic types | `useForFoldersAndItems` |
| 1 | dynamic list | `DynamicListFormExtInfo.groupList` |
| 2 | document | `DocumentFormExtInfo.autoTime` |
| 3 | document | `DocumentFormExtInfo.usePostingMode` |
| 4 | document | `DocumentFormExtInfo.repostOnWrite` |
| 5 | report | `ReportFormExtInfo.reportResult` |
| 6 | report | `ReportFormExtInfo.detailsInformation` |
| 7 | report | `ReportFormExtInfo.settingsForm` |
| 20 | report | `ReportFormExtInfo.currentVariantPresentationField` |
| 21 | report | `ReportFormExtInfo.showState` |
| 23 | report, settings composer | `userSettingsGroup` |
| 27 | report | `ReportFormExtInfo.reportResultViewMode` |
| 29 | report | `ReportFormExtInfo.viewModeApplicationOnSetReportResult` |

### Consequence for positions

Every pair in an inline bag adds two members, so everything behind the bag moves by 2 per pair. Child items move it further. Root positions behind `[18]`, such as `[32]` and `[52]` below, and the table position `[60]` are true **only for the control form of that probe**.

## 4. Properties With Ordinary Places

"Envelope" means a path in the whole form body, where the panels and attributes are siblings of the root record. All other paths are inside the record of the host. "Container" means the data names the enclosing record or list, not one scalar slot.

| Property | Host, path | Kind | Meaning |
|---|---|---|---|
| `Form.settingsStorage` | form root `[8]` | slot | uuid of the settings storage |
| `FormStandardCommandSource.excludedCommands` | form root `[32]`; table `[60]` | container | `{count, uuid of each excluded command}` |
| `ButtonGroupExtInfo.commandSource` | button group `[20][1]` | container | `{0, uuid of the source}` |
| `CommandBarExtInfo.commandSource` | command bar `[20][2]` | container | same |
| `PopupGroupExtInfo.commandSource` | popup `[20][2]` | container | same |
| `Form.commandInterface` | envelope `[6]`, `[7]` | container | both panels, each `{0,count,item,...}` |
| `FormCommandInterface.navigationPanel` | envelope `[6]` | container | navigation panel |
| `FormCommandInterface.commandBar` | envelope `[7]` | container | command bar |
| `FormCommandInterfaceItems.cmiFragmentRecord` | envelope `[6][2]` | container | first item record of the panel |
| `FormCommandInterfaceItem.command` | envelope `[6][2][2]` | container | `{command id, uuid}` |
| `FormCommandInterfaceItem.commandParameter` | envelope `[6][2][3]` | container | data path passed to the command |
| `FormCommandInterfaceItem.type` | envelope `[6][2][4]` | slot | `Auto` 0, `Added` 1 |
| `FormCommandInterfaceItem.group` | envelope `[6][2][5]` | container | `{0, uuid of the command group}` |
| `FormCommandInterfaceItem.index` | envelope `[6][2][6]` | slot | order number |
| `FormCommandInterfaceItem.userVisible` | envelope `[6][2][8][1][1][1]` | slot | common visibility flag, 1 or 0 |
| `Form.conditionalAppearance` | envelope, from `[3][4]` to the end of `[3]` | container | a range after the attributes: count, fields, then the settings XML. The document is published decoded: its bytes are replaced by a digest in `containerValues` and the elements that differ are in `documents` |
| `Form.mobileDeviceCommandBarContent` | form root `[52]` | container | ordered list `{50 or 59,count,...}` |
| `GeographicalMapFieldExtInfo.borderColor` | map field `[39][7]` | container | colour record: kind `[1]`, value `[2][0]` |
| `GeographicalMapFieldExtInfo.output` | map field `[39][5]` | slot | `Auto` 0, `Enable` 1, `Disable` 2 |
| `InputFieldExtInfo.choiceForm` | input field `[39][25]` | slot | uuid of the choice form |
| `ValueListItem.presentation` | input field `[39][1][2]` | slot | text of a choice list item |
| `ValueListItem.value` | mobile bar `[52][3]` | container | typed value of the first item |
| `AccountTypeValue.value` | input field `[39][1][3][2][2]` | container | account type as the item value: `Active` 0, `Passive` 1, `ActivePassive` 2 |
| `ValueListItem.checkState` | input field `[39][1][4][0]` | slot | check state of a choice list item |

**Command interface item record:** `{3,id,command,parameter,type,group,index,default visible,visible}`. `default visible` (member `[7]`) is taken from the form writer and was not measured here.

## 5. Extension Forms

An adopted common form in an extension, imported and saved with `--extension`. Paths are in the whole body of the `.cfe` form.

| Property | Path | Meaning |
|---|---|---|
| `Form.baseForm` | `[9]` | the whole base form snapshot |
| `EventHandlerExtension.callType` | `[1][19]` in the probe | event record `{count,event,name,1,0,event,code,...}` |
| `CommandHandlerExtension.callType` | `[5][2]` | command record, tail `...,count,code,...` |
| `FormExtensionCommandHandlerContainer.handlers` | `[5][2]` | list of handlers in the same record |

| Call type | Stored as |
|---|---|
| `Before` | primary name, code 0 |
| `Override` | primary name, code 2 |
| `ChangeAndValidate` | primary name, code 3 |
| `After` | count 2, **empty** primary name with code 0, then a second pair: name, code 1 |

- **Both handlers of a command:** `Before` and an explicit `callType="After"` give the primary name with code 0 and a second pair `name,1`.
- **A plain second `<Action>` is not `After`.** The platform replaces the first handler with it and exports one `Before` action. The form writer in this repository assumes `After` for a plain second action and refuses an explicit second `callType="After"`, so here it differs from the platform. Pull request `#1641` (open at the time of writing) makes the writer store handlers as the platform does. This observation is **not** one of the probes of this scene: the collector supplies only explicit `callType` values, and its `BeforeAfter` probe carries `callType="After"`. The replacement by a plain second action comes from a separate measurement of the handler lists on the same three builds (issue `#1637`).
- **`ExtensionUserChangedPropertyEntry`:** `Width` of the adopted form and of its input field, changed against the base form, moved only their own slots (`[1][3]` and `[1][25][39][2]`). There was no other mark in the body. This rests on two integer properties; the metadata of the `.cfe` outside the form body was not examined.

## 6. Settings of Elements and Attributes

Scene `settings`, 10 properties, the same places on all three builds. Paths are inside the record of the host.

| Property | XML | Stored as |
|---|---|---|
| `Button.parameter` | `<Parameter xsi:type="xr:MDObjectRef">` or `xsi:type="v8:TypeDescription"` | button `[33]`: `{"U"}` unset; `{"#",fc01b5df-...,<uuid>}` metadata reference (uuid assigned by the import); `{"#",f5c65050-...,{"Pattern",...}}` type |
| `Addition.source` | `<AdditionSource>` with `<Item>` and `<Type>` | addition `[19]`: `{<table id>,<type>}`, `{-1,-1}` when none; `SearchStringRepresentation` 0, `ViewStatusRepresentation` 1, `SearchControl` 2 |

**Correction:** the first version of this page said that `Addition.source` is not stored in the form. That was wrong: it was not a platform measurement, and the platform does store it.

Settings of an attribute are pairs of its bag in `[14]` (section 3). Except for `listSettings`, the XML is one `<Settings>` element and the value is `{"#",<type uuid>,<document>}`:

`Chart` (`ChartExtInfo.chart`), `GanttChart` (`GanttChartExtInfo.ganttChart`), `Dendrogram` (`DendrogramExtInfo.dendrogram`), `Planner` (`PlannerExtInfo.plannerSettings`), `GeographicalMap` (`GeographicalSchemaExtInfo.geographicalSchema`), `Flowchart` (`GraphicalSchemeExtInfo.graphicalScheme`), `Moxel` (`SpreadsheetDocumentExtInfo.spreadsheetData`).

`DynamicListExtInfo.listSettings` is up to seven pairs: `Filter`, `Order`, `Appearance`, `Group`, `GroupSelectedSettingId`, `GroupSelectedSettingViewMode`, `GroupSelectedSettingPresentation`.

- A filter, order or conditional appearance with an item adds `Filter`, `Order` or `Appearance`. `itemsViewMode` alone, or a grouping item, changes all four `Group...` entries.
- `itemsUserSettingID` alone, with view mode `Normal`, stores nothing. An empty `<ListSettings/>` makes the platform write all seven entries.
- `Appearance`: the platform rewrites the exported value, so the key is listed in `normalizedBagDiffs` only, not in `bagPaths`, `bagValuesByKey` or `bagKeyFeatures`.

## 7. Cells That the Import Does Not Fill

Scene `cells`, 11 properties, `8.5.x` only. The native import drops these tags, so no XML probe reaches them. Instead one cell of a form body inside a saved `.cf` was changed, the file was loaded, and the export answered with a tag. The control body went through the same patch.

| Host record | Cell | Property | Values the export answered to |
|---|---|---|---|
| auto command bar of a form or table | `[20][3]` | `AutoCommandBar.appearanceMode` | 0 `Auto` (control, not written), 1 `CommandBar`, 2 `UsualGroup` |
| input field | `[69]`, `[70]` | `FormField.showInCard`, `.fixInCard` | `showInCard`: 1 default, 0 `false`. `fixInCard`: 0 `false`, 1 `true`, 2 unset |
| column group | `[20][12]`, `[20][13]` | `ColumnGroupExtInfo.showInCard`, `.fixInCard` | the same values as for a field |
| table | `[107]` | `SelectedItemsActionsPanelHolder.selectedItemsActionsPanel` | panel record of kind 10 |
| table | `[113]` | `RowActionsPanelHolder.rowActionsPanel` | panel record of kind 11 |
| selected items panel | `[20][1]` | `SelectedItemsActionsPanel.fillStdCommands` | 1 default, 0 `false` |
| selected items panel | `[20][2]` | `SelectedItemsActionsPanel.horizontalAlign` | 0 default, 1 `Center`, 2 `Right` |
| selected items panel | `[20][3]` | `SelectedItemsActionsPanel.appearanceMode` | 0 `Auto`, 1 (control, not written), 2 `UsualGroup` |
| row actions panel | `[20][1]` | `RowActionsPanel.fillStdCommands` | 1 default, 0 `false` |

- **For a writer:** `AppearanceMode` of an auto command bar, `FixInCard` and `ShowInCard` cannot be set through the native import. A writer that wants them must put them into the body itself.
- **The two panels have no XML;** the platform creates them. Their cells were named by putting the panel record in the place of the table's command bar, where the export answers with the command bar's tags.
- Positions are those of the minimal control records and shift on other forms. The panel records themselves are placed by observation; no cell is written for them.

## 8. Properties Without a Measured Value

`FormItem.origin` has a known place, `[2]` of the item record, but no XML; the other rows have no proven place. The verdicts combine measurements with inference, and each reason in the data says which is which.

Counts are for `8.5.x`. The full reason of each property is in `features`.

| Verdict | Properties | What was observed |
|---|---|---|
| `not_stored` | 14 `FormStandardCommand` properties | An excluded command is a bare GUID. An attribute on `ExcludedCommand` is refused and a neighbouring `Command` element changes nothing. Tried for 5; the other 9 follow from the record |
| `not_stored` | `FormStandardCommandSource.commands` | The record holds only the count and GUIDs of excluded commands |
| `not_stored` | 7 `extInfo` holders | No value of their own: members go into the item's own cells. Rests on the repository's writer and published places, not on a probe of the holder |
| `not_stored` | 6 `DataPathReferredObject` properties, `AbstractDataPath.objects`, `.extraPaths` | The body keeps a path as member ids and XML as one text; neither has a place for these |
| `not_stored` | `MultiLanguageDataPath.activeLanguage`, `.paths` | One path per item; EDT exports only the active one. The class is obsolete (a press report, not measured). A real multi-language attribute was not tested |
| `not_stored` | `FormAttribute.comment`, `FormCommand.comment`, `FormParameter.comment` | The tag leaves the body the same. In a real Designer configuration no string cell of these records is left over for a comment; whether one was ever entered is not known, so this is inferred (`8.3` records) |
| `not_stored` | `Form.interfaceType` | The tag leaves the body the same, and so do four interface compatibility modes on `8.5.x` (`8.3.27` ran `Taxi` only) |
| `not_stored` | `Group.degeneratable` | No tested cell of seven kinds of groups answers with the tag (`8.3.27`, `8.5.4`). Only the usual group was walked in full, and some cells refuse every tried value |
| `not_stored` | `ExtensionAdoptedProperty.adopted`, `.unchanged`, `FormVisualEntity.userChangedProperties` | Changing the title, `ReadOnly`, `Visible` or an event of an adopted item changes only those cells; the platform compares with `BaseForm` |
| `not_stored` | `ExtensionUserChangedPropertyEntry.key`, `.value` | The `Width` measurement of section 5 |
| `not_stored` | `FormItem.positionChanged` | Moving an adopted item changes only the order of records |
| `not_stored` | `Form.extensionForm` | The base form record stays the same when the extension form changes |
| `not_stored` | `Form.commandPanelGlobalCommandSource` | The reference is on the item, as `CommandSource` `FormCommandPanelGlobalCommands`; no cell of the form record answers with a tag of this property (`8.3.27`, `8.5.4`) |
| `derived` | `FormItem.origin` | 3 for an item that `BaseForm` has, 0 for the extension's own, 1 on generated `8.5` panels. No tag; the name is inferred |
| `derived` (`8.5.x`) | `Table.complexSettingsViewMode` | The export writes `Show` for a table on `Composer.UserSettings` whatever the import says. No successfully tested cell changes it. `DontShow` set in Designer is untested. On `8.3.27` (`not_stored`) it is never exported |
| `no_xml` | `CommandBarHolder.topCommandBar`, `.bottomCommandBar`, `.fABCommandBar` | The tags leave body and export the same. `8.5.4` accepts a panel record in six places of the form record with the same export; which place is which bar is not known |

## 9. Limits

- `ValueListItem.checkState` is accepted but not stored in the mobile command bar. A `presentation` there makes the platform hang (60 s timeout).
- `FormCommandInterfaceItem.command`: every probe used a form command, so the uuid half stayed constant.
- `borderColor`: on `8.5.x` the trailing member `[39][7][3]` equals the kind. A separate meaning is not proven.
- `cells`: only a few values of each cell were tried, and a refused value says nothing about its meaning.
- Enum literals come from several sources, named per record in `enumSource`: `Form.xcore` of an installed EDT, `Common.xcore` inventory in the repository, the repository's form writer (`choiceFoldersAndItems`, `useForFoldersAndItems`) and test fixtures (`period`, one literal).
- `verify` does not support scene collections, so there is no repeat run on the platform.

## 10. Checks

A separate parser recomputed the `dynamic-list`, `forms`, `commands` and `values` records from the raw form bodies. It found the bytes right, but nine properties described at the wrong place: a record version read as a bag counter, an ordered list read as a bag, a leaf reported instead of its record. The tool was corrected and the `commands` and `values` scenes were collected again. The five properties added in that second run (command parameter, type and user visibility; choice item check state and presentation) were then recomputed from the raw bodies with a separate parser in all three builds, with no difference. The `extension` scene was checked the same way.

An independent parser also compared all records of the `settings` and `cells` scenes with the raw form bodies on the three builds: no difference, including the absent records on `8.3.27`.

## 11. Reproducing

Python 3.10+ from the checkout root, and `ROOT/<build>/bin/ibcmd.exe` for each build. Collect each scene into its own short work directory, for `SCENE` = `dynamic-list`, `forms`, `commands`, `values`, `settings`, `cells`, `extension`:

```text
python tools/form_oracle_rest.py run --scene SCENE --work WORK_SCENE --ibcmd-root ROOT \
    --platforms 8.3.27.2214:2.20 8.5.1.1621:2.21 8.5.4.2145:2.22 --edt-plugins-dir EDT_PLUGINS
python tools/form_oracle_rest.py build --work WORK_SCENE --out OUT_SCENE
```

Then merge the results into one file per build:

```text
python tools/form_oracle_rest.py merge-scenes --in OUT_dynamic-list OUT_forms OUT_commands OUT_values OUT_settings OUT_cells OUT_extension --out OUT
```

`merge-scenes` requires every scene but `extension`, one per directory, with the same builds. `extension` is optional.
