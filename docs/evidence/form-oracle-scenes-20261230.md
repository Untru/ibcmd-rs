# Form Oracle: Scenes for the Stage 2 Features (`#1622`, 2026-12-30)

The 101 features that stage 1 (`form-oracle-rest-20261230.md`) left for later, measured through native `ibcmd.exe` inside small synthetic configurations ("scenes").

- **Tools:** `tools/form_oracle_scenes.py`, `tools/form_oracle_scenes_forms.py`, `tools/form_oracle_extension.py`, run through `tools/form_oracle_rest.py` (offline tests: `tools/coverage/test_form_oracle_scenes*.py`, `test_form_oracle_extension.py`; design: `openspec/changes/measure-form-scenes/`)
- **Data:** `crates/ibcmd-schema/data/form-oracle-scenes-<build>.json`, one merged report per build, one block per scene under `platforms[0].scenes`.

**Read this first:** most of these properties have no slot number. They live in property bags and must be found by key (section 3).

## 1. Builds

| Platform | XML | `ibcmd.exe` SHA-256 (prefix) | Records |
|---|---|---|---:|
| `8.3.27.2214` | `2.20` | `11c77778927faef8` | 70 |
| `8.5.1.1621` | `2.21` | `067a263a70f23dee` | 70 |
| `8.5.4.2145` | `2.22` | `a42c998bcae0afa5` | 70 |

A record is one property on one host, so there are more records than measured features.

**Do the builds agree?** Feature statuses and bag keys are the same in all three. The `8.5.1` and `8.5.4` records are identical. `8.3.27` differs from them in five records:

- `GeographicalMapFieldExtInfo.borderColor`: one more changed member on `8.5.x`, `[39][7][3]`.
- `Form.mobileDeviceCommandBarContent`: the leading number of the record is `50` on `8.3.27` and `59` on `8.5.x`.
- `Form.conditionalAppearance`: the XML document stored inside the value differs.
- `CommandHandlerExtension.callType` and `FormExtensionCommandHandlerContainer.handlers`: the command record `[5][2]` starts with `9` on `8.3.27` and with `11` on `8.5.x`, which also adds two members `0,0` at its end. Handlers and codes are at the same places.

## 2. Outcomes

| Outcome | Features |
|---|---:|
| Measured: a key in a property bag (`measured_bag`) | 39 |
| Measured: only the enclosing record or list is named (`measured_container`) | 20 |
| Measured: a slot (`measured`) | 8 |
| Not stored in the form | 32 |
| Not probed | 2 |
| **Total** | **101** |

The 67 measured features by scene: `dynamic-list` 24, `forms` 15, `commands` 14, `values` 10, `extension` 4.

- **Not stored (32):** 14 `FormStandardCommand` properties, 6 `DataPathReferredObject` properties, 7 `extInfo` holders, `Addition.source`, `Form.commandPanelGlobalCommandSource`, `Form.extensionForm`, `ExtensionUserChangedPropertyEntry.key` and `.value`. The last two rest on a measurement (section 5). The other 30 are **not platform measurements**: the reason comes from the EDT model or from the XML the form writer emits. Each reason is in `features`.
- **Not probed (2):** `MultiLanguageDataPath.activeLanguage` and `.paths` have no proven XML shape.

## 3. Property Bags

A bag stores only the properties present, so a property is identified by its key, not by its position. There are two kinds:

| Kind | Shape | Where | Notation in the data |
|---|---|---|---|
| name, value | a list `{0,<count>,"Name",<value>,...}` | member `[14]` of a dynamic list or value list attribute | `[14][1].QueryText` (`[1]` is the count) |
| number, value | `<count>,<key>,<value>,...` inline in a longer record, keys ascending | form root, count at `[18]`; table, count at `[54]` | `[54].5` (count at `[54]`, key 5) |

A value is a typed list such as `{"S",...}`, `{"N",...}`, `{"B",...}`, `{"#",...}`. The wire value of each probe is in `bagValuesByKey`. Key to property maps are in `bagKeyFeatures`, per scene and host.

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
| `Form.conditionalAppearance` | envelope, from `[3][4]` to the end of `[3]` | container | a range after the attributes: count, fields, then the settings XML in base64 |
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
- **A plain second `<Action>` is not `After`.** The platform replaces the first handler with it and exports one `Before` action. The form writer in this repository assumes `After` for a plain second action and refuses an explicit second `callType="After"`, so here it differs from the platform.
- **`ExtensionUserChangedPropertyEntry`:** `Width` of the adopted form and of its input field, changed against the base form, moved only their own slots (`[1][3]` and `[1][25][39][2]`). There was no other mark in the body. This rests on two integer properties; the metadata of the `.cfe` outside the form body was not examined.

## 6. Limits

- `ValueListItem.checkState` is accepted but not stored in the mobile command bar. A `presentation` there makes the platform hang (60 s timeout).
- `FormCommandInterfaceItem.command`: every probe used a form command, so the uuid half stayed constant.
- `borderColor`: on `8.5.x` the trailing member `[39][7][3]` equals the kind. A separate meaning is not proven.
- Enum literals come from several sources, named per record in `enumSource`: `Form.xcore` of an installed EDT, `Common.xcore` inventory in the repository, the repository's form writer (`choiceFoldersAndItems`, `useForFoldersAndItems`) and test fixtures (`period`, one literal).
- `verify` does not support scene collections, so there is no repeat run on the platform.

## 7. Checks

A separate parser recomputed the `dynamic-list`, `forms`, `commands` and `values` records from the raw form bodies. It found the bytes right, but nine properties described at the wrong place: a record version read as a bag counter, an ordered list read as a bag, a leaf reported instead of its record. The tool was corrected and the `commands` and `values` scenes were collected again. The five properties added in that second run (command parameter, type and user visibility; choice item check state and presentation) were then recomputed from the raw bodies with a separate parser in all three builds, with no difference. The `extension` scene was checked the same way.

## 8. Reproducing

Python 3.10+ from the checkout root, and `ROOT/<build>/bin/ibcmd.exe` for each build. Collect each scene into its own short work directory, for `SCENE` = `dynamic-list`, `forms`, `commands`, `values`, `extension`:

```text
python tools/form_oracle_rest.py run --scene SCENE --work WORK_SCENE --ibcmd-root ROOT \
    --platforms 8.3.27.2214:2.20 8.5.1.1621:2.21 8.5.4.2145:2.22 --edt-plugins-dir EDT_PLUGINS
python tools/form_oracle_rest.py build --work WORK_SCENE --out OUT_SCENE
```

Then merge the results into one file per build:

```text
python tools/form_oracle_rest.py merge-scenes --in OUT_dynamic-list OUT_forms OUT_commands OUT_values OUT_extension --out OUT
```

`merge-scenes` requires the first four scenes, one per directory, with the same builds. `extension` is optional.
