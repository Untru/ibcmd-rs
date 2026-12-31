# Form Oracle: Features Outside the Phase 0 Matrix (`#1622`, 2026-12-30)

Black-box measurement through native `ibcmd.exe` (synthetic Designer XML, import, save, export, compare), extending the phase 0 matrix without changing it.

- **Tool:** `tools/form_oracle_rest.py` (offline tests: `tools/coverage/test_form_oracle_rest.py`; design: `openspec/changes/extend-form-oracle/`)
- **Data:** `crates/ibcmd-schema/data/form-oracle-rest-<build>.json`, one compact report per build. Full reports with probe histories and raw observations are not in the repository.
- **Enum literals:** for 127 enums, read from `Form.xcore` of an installed EDT (2026.2.2), as in phase 0; 8 more domains are candidate literals.

## 1. Builds

| Platform | XML | `ibcmd.exe` SHA-256 (prefix) | Probes | Phase 0 build |
|---|---|---|---:|---|
| `8.3.27.2214` | `2.20` | `11c77778927faef8` | 8,079 | `8.3.27.2214` |
| `8.5.1.1621` | `2.21` | `067a263a70f23dee` | 8,079 | `8.5.1.1150` |
| `8.5.4.2145` | `2.22` | `a42c998bcae0afa5` | 8,290 | `8.5.4.2072` |

## 2. Scope

`Form.xcore` has 919 features. The phase 0 matrix holds 717: 593 measured, 124 skipped as complex. The other 202 are absent because the catalogue does not carry inheritance (`Title`, `Visible`, `DataPath`, `ToolTip` and others). This work covers these 326:

| Outcome | Features |
|---|---:|
| Result in at least one build: a slot, a container or region coordinates | 183 |
| Result in at least one build: only child elements or a normalized value | 7 |
| Left for stage 2: dynamic list, settings composer, conditional appearance, command interface, embedded documents, `baseForm`, `extInfo` and others | 101 |
| Marked transient in the model, not measured | 26 |
| Not proven | 9 |

Not proven:

- `Button.parameter`: the native export fails.
- `Table.complexSettingsViewMode`: `8.3.27` omits it on export; both `8.5.x` builds export every value as `Show`.
- `ColumnGroupExtInfo.fixInCard`, `FormField.fixInCard`, `Form.interfaceType`, `AutoCommandBar.appearanceMode`, `FormAttribute.comment`, `FormCommand.comment`, `FormParameter.comment`: no tried XML spelling was stored.

The platform silently ignores unknown XML tags. An accepted import proves nothing: a value counts only when the body changes and the export returns it. The reports also keep a storage change that the export omits, for example `Visible.userVisible` on `Button`: the record is `region` with `exportOmitted` and `noRoundTrip` set in `crates/ibcmd-schema/data/form-oracle-rest-*.json`.

## 3. Records

A record is one property on one host, so these numbers are not feature coverage.

| Status | Meaning | `8.3.27` | `8.5.1` | `8.5.4` |
|---|---|---:|---:|---:|
| `measured` | confirmed scalar slot | 951 | 1,063 | 1,102 |
| `multi_slot` | several slots | 193 | 264 | 270 |
| `measured_container` | only the enclosing member is known | 335 | 346 | 358 |
| `region` | structural edit, no scalar slot | 68 | 68 | 69 |
| `normalized` | export rewrites the literal | 13 | 14 | 14 |
| `child_identity` | only child ids or names | 63 | 63 | 65 |
| `no_storage_change` | body does not change | 0 | 1 | 1 |
| `not_applicable_to_host` | stored only by other hosts | 736 | 736 | 742 |
| `absent_in_build` | stored on this host in another build | 195 | 0 | 2 |
| `shape_unproven` | nothing proven; not the same as unsupported | 183 | 182 | 186 |
| `not_probed` | excluded after a hang | 118 | 118 | 122 |
| `native_error` | timeout or failed export | 28 | 28 | 28 |
| `host_not_stored` | the control itself is dropped | 3 | 3 | 2 |

## 4. Slot Numbers Are Relative to the Minimal Control Form

`UserVisible`, child elements and attribute columns insert members and shift everything after them on real forms. So do `Table.viewMode` and `Table.rowFilter`, but they are not members with a place of their own: each is a `key,value` pair in the table's property bag (count at `[54]`; keys 3 and 13), so find them by key. **Do not apply a slot number to a real form as it is.** The same holds for the slots in the phase 0 matrix, and so for any schema generated from it (`#1626`).

Example, all three builds: on a minimal button `Visible.visible` is at `[26]`. With `UserVisible` set, the one member at `[3]` becomes two (`insertionPoints.Button`: `start` 3, `controlLength` 1, `probeLength` 2), so the same value is at `[27]`.

Each report has `pathBase` and `insertionPoints` (root level only). Records carry `afterInsertion` and `nestedShift`. Several features can edit the same region, so do not add their lengths up blindly. A `region` or `measured_container` record is not a scalar slot.

## 5. Events

`OnChange` of a field is stored in the common list `[40]`. All other events sit in a list inside the element-specific block. 12 field kinds showed both lists. Paths below are the same in all three builds, on minimal forms:

| Host | List for events other than `OnChange` |
|---|---|
| `InputField` | `[39][36]` |
| `SpreadSheetDocumentField` | `[39][18]` |
| `PictureField` | `[39][16]` |
| `CalendarField` | `[39][14]` |
| `LabelField` | `[39][12]` |
| `PlannerField` | `[39][7]` |
| `GraphicalSchemaField` | `[39][6]` |
| `ChartField`, `DendrogramField`, `GanttChartField`, `HTMLDocumentField`, `PeriodField` | `[39][5]` |
| `LabelDecoration` / `PictureDecoration` | `[18][5]` / `[18][10]` |
| `Pages` | `[20][2]` |
| `UsualGroup` (`8.5.x`; `Click` is ignored on `8.3.27`) | `[20][33]` |
| `Table` (includes `OnChange`) / `Form` | `[55]` / `[19]` |

The other field kinds showed only `OnChange`. Event paths shift too: with `UserVisible` set on an input field, `[39][36]` and `[40]` become `[40][36]` and `[41]`.

On `Table` 27 names were ignored and 11 stored; on `Form` 13 and 28. **"Ignored" on these two hosts is not proof that the event is unsupported:** it may need a data source or a main attribute that the probe form does not have. The files mark all of them `needsContext`.

Six of the ignored names on each host are stored when the event is written by its UUID (mapping in `form_events.rs`): `AfterWrite`, `AfterWriteAtServer`, `BeforeWrite`, `BeforeWriteAtServer`, `OnReadAtServer`, `OnWriteAtServer` on `Form`; `AfterDeleteRow`, `BeforeAddRow`, `BeforeDeleteRow`, `BeforeEditEnd`, `BeforeRowChange`, `OnStartEdit` on `Table`.

## 6. Checks

- **Against phase 0:** no difference in any build.

| Build | Same slots | Slot inside a measured container | Phase 0 slots not re-measured here |
|---|---:|---:|---:|
| `8.3.27` | 307 | 30 | 157 |
| `8.5.1` | 319 | 34 | 187 |
| `8.5.4` | 317 | 35 | 188 |

- **Independent recomputation:** a reviewer recomputed 8,283 records of the main collection from the raw form bodies with a separate parser and found no wrong slot, wire value or container. The event probes were collected later and checked the same way: 616 host and event pairs, no difference in list path, handler slot, wire value or status.
- **Repeat on the platform** (`verify`, sample of the main collection): `8.3.27.2214` 233 probes, no difference; `8.5.1.1621` 254 probes, no difference; `8.5.4.2145` 269 probes, no difference.
- **Phase 0 probes repeated on `8.3.27`:** 163, same results except the refusal class of two (`ViewStatusAdditionExtInfo.border`, `Button.placementArea`).

## 7. Limits

- 118 / 118 / 122 nested-element combinations were not probed after a hang on a representative host.
- 28 native errors per build; 27 are 60 s timeouts.
- `8.5.1.1150` and `8.5.4.2072`, used in phase 0, were not measured.

## 8. Reproducing

Python 3.10+ from the checkout root, a short dedicated local work directory, and `ROOT/<build>/bin/ibcmd.exe` for each build:

```text
python tools/form_oracle_rest.py run --platforms 8.3.27.2214:2.20 8.5.1.1621:2.21 8.5.4.2145:2.22 --ibcmd-root ROOT --work WORK --edt-plugins-dir EDT_PLUGINS
python tools/form_oracle_rest.py build --work WORK
python tools/form_oracle_rest.py verify --ibcmd-root ROOT --work WORK
```

The published files were assembled from a main collection plus a supplementary event collection (`events --work WORK --ibcmd-root ROOT`), not from one fresh `run`.
