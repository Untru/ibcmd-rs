# Phase 0 Clean-Room Form Oracle Matrix (`#1622`, 2026-12-29)

Clean-room differential black-box measurement of 1C:Enterprise managed forms across
three installed native `ibcmd.exe` releases using synthetic Designer XML probes derived
from `crates/ibcmd-schema/data/edt-2025.2.3-feature-semantics.json` (`model/Form.xcore`).

- **Tool:** `tools/form_oracle.py` (offline tests: `tools/test_form_oracle.py`)
- **Artifact:** `crates/ibcmd-schema/data/form-oracle-matrix-8.3.27-8.5.1-8.5.4.json`
- **Provenance:** 100% clean-room black-box `ibcmd.exe` import → save (`.cf`) → export (`Form.xml`) AST diff; no private inputs, no absolute paths.

## 1. Platform Authorities & Coverage Summary

| Platform | XML | `CompatibilityMode` | `ibcmd.exe` SHA-256 (prefix) | Control Kinds | Probed Features | Measured Exact Slots | Unchanged / Default | Rejected by Platform | Wall Time |
|---|---|---|---|---:|---:|---:|---:|---:|---:|
| `8.3.27.2214` | `2.20` | `Version8_3_27` | `11c77778927faef8` | 38 | 593 | **494** (83.3%) | 85 | 14 | 400.8 s |
| `8.5.1.1150` | `2.21` | `Version8_5_1` | recorded in JSON | 38 | 593 | **540** (91.1%) | 38 | 15 | 355.8 s |
| `8.5.4.2072` | `2.21` | `Version8_5_4` | recorded in JSON | 38 | 593 | **540** (91.1%) | 38 | 15 | 390.1 s |

- Total executed black-box probes: **4,263** (`1,421` property probes × `3` platforms) + **114** control-kind probes.
- All `127` `Form.xcore` enum literal lists were loaded cleanly; every `boolean` was probed with both `true` and `false` to separate wire slot encoding from default omission.

## 2. Measured Container & Sub-Bag Revisions (`8.3.27` → `8.5.1` → `8.5.4`)

| Control Kind | `8.3.27.2214` | `8.5.1.1150` | `8.5.4.2072` | Notes |
|---|---|---|---|---|
| `Form` (root) | `r50` (48 slots) | `r59` (60 slots) | `r59` (60 slots) | +12 root slots in 8.5.1 |
| `Table` | `r55` (99 slots) | `r73` (127 slots) | `r73` (127 slots) | +28 table slots in 8.5.1 |
| `Field` (base, all 21 kinds) | `r37` (59/60 slots) | `r48` (74/75 slots) | `r48` (74/75 slots) | `*ExtInfo` sub-bag at `slot[39]` |
| `InputField` sub-bag | `r36` (66) | `r38` (71) | `r38` (71) | `multipleValuesPicture` active in `8.5.4` |
| `LabelField` sub-bag | `r11` (20) | `r12` (21) | `r12` (21) | |
| `CheckBoxField` sub-bag | `r11` (13) | `r13` (15) | `r13` (15) | |
| `PictureField` sub-bag | `r10` (24) | `r12` (26) | **`r14` (26)** | 8.5.4 revision bump (+2) |
| `RadioButtonField` sub-bag | `r8` (12) | `r11` (15) | `r11` (15) | |
| `SpreadSheetDocumentField` sub-bag | `r13` (32) | `r15` (34) | `r15` (34) | `pointerType` active in `8.5.4` |
| `HTMLDocumentField` sub-bag | `r3` (13) | `r4` (14) | `r4` (14) | |
| `RepresentableDocumentField` | absent | absent | **`r48`, sub `r0` (13)** | New field kind in `8.5.4` |
| `Group` (base, all 7 kinds) | `r22` (30/32 slots) | `r22` (30/32 slots) | `r22` (30/32 slots) | `*ExtInfo` sub-bag at `slot[20]` |
| `UsualGroup` sub-bag | `r29` (29) | `r38` (42) | `r38` (42) | |
| `Page` sub-bag | `r18` (20) | `r22` (24) | `r22` (24) | |
| `ColumnGroup` sub-bag | `r2` (12) | `r5` (16) | `r5` (16) | |
| `CommandBar` / `Popup` sub-bag | `r1` / `r7` | `r2` / `r8` | `r2` / `r8` | |
| `Button` | `r31` (52 slots) | `r34` (59 slots) | `r34` (59 slots) | |
| `Decoration` (base, both kinds) | `r12` (36 slots) | `r12` (36 slots) | `r12` (36 slots) | `*ExtInfo` sub-bag at `slot[18]` |
| `PictureDecoration` sub-bag | `r4` (13) | `r6` (15) | **`r8` (15)** | 8.5.4 revision bump (+2) |
| `Addition` (all 3 kinds) | `r5` (24 slots) | `r6` (25 slots) | `r6` (25 slots) | `*ExtInfo` sub-bag at `slot[13]` |

## 3. Key Cross-Platform Property Deltas (49 Detected)

- **8.3.27 → 8.5.1:** 45 properties transition from `unchanged_or_default` (ignored/absent in `8.3.27`) to exact measured slots in `8.5.1` (e.g., `Form.childItemsTitleLocation` `[56]`, `FormField.appearanceInCard` `[65]`, `FormField.autoWidthInTable` `[71]`, `FormField.cellHyperlinkDisplayVariant` `[73]`, `UsualGroupExtInfo.backPictureEffect` `[20][30]`, `Table.autoMaxCardHeight` `[117]`, `Button.showAsCard`, `CheckBoxFieldExtInfo.tumblerRepresentation`, `RadioButtonsFieldExtInfo.orientation`, `InputFieldExtInfo.textSize`, `InputFieldExtInfo.timeChoiceMode`).
- **8.5.1 → 8.5.4:**
  - New `RepresentableDocumentField` (`r48`, sub-bag `r0`, 13 slots).
  - `InputFieldExtInfo.multipleValuesPicture` and `SpreadSheetDocFieldExtInfo.pointerType` transition to `measured_slot` in `8.5.4.2072`.
  - `PictureField` (`r12 → r14`) and `PictureDecoration` (`r6 → r8`) bump revisions alongside a behavioral delta on `pictureColor`.

## 4. Next Steps (Phases 1–4 of `#1622`)

1. Expand oracle probes to the remaining 124 complex/collection features (`DataPath`, `FieldsMap`, `ChoiceParameters`, `DynamicList`, `SettingsComposer`, `ConditionalAppearance`), `BaseForm` / `.cfe` adoption, and `CompatibilityMode` gates (`Version8_3_18` vs `Version8_3_27`).
2. Generate declarative versioned schemas in `crates/ibcmd-form-schema` directly from `form-oracle-matrix-8.3.27-8.5.1-8.5.4.json` and wire `FormIr` codecs into production `cf export` / `cf bootstrap` / `convert`.
