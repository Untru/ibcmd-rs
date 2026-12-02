# Milestone 0.8 EDT Parity, Authentic EDT Oracle & Direct Import Evidence

Verification recorded on Windows (`x86_64`) against the pinned `1c-fixtures`
combined coverage corpora (`8.3.27.2214` XML 2.20 and `8.5.1.1150` XML 2.21),
installed **1C:EDT `2025.2.3+30`** (`1cedtcli.exe`), installed **1C:Enterprise
`8.3.27.2214`** and **`8.5.1.1150`** (`ibcmd.exe`), and **SQL Server 2025**.

## Tool Versions

| Component | Version / Identity |
| --- | --- |
| `ibcmd-rs` | `0.4.1` (`feat/0.8-edt-parity-and-direct-import`) |
| Authentic EDT | `1c-edt-2025.2.3+30-x86_64` (`1cedtcli.exe`) |
| 1C Platform (XML 2.20) | `8.3.27.2214` (`ibcmd.exe`) |
| 1C Platform (XML 2.21) | `8.5.1.1150` (`ibcmd.exe`) |
| SQL Server | Microsoft SQL Server 2025 (`17.0.1155.3`) |
| Coverage corpora | `tests/fixtures/1c-fixtures/coverage/8.3.27.2214/combined/native` (2,478 files) and `8.5.1.1150/combined/native` (2,976 files) |

## 1. Offline `XML ↔ EDT` Conversion Parity (`#355`, `#356`, `#357`)

| Route | Total Files | Byte-Identical | Diff Breakdown | Status |
| --- | ---: | ---: | --- | --- |
| `1c-fixtures 8.3.27` `XML → EDT → XML` (with `.ibcmd-provenance`) | 2,470 | **2,470 (100.00%)** | `0` diffs | PASS |
| `1c-fixtures 8.3.27` `XML → EDT →` **no provenance** `→ XML` | 2,478 | **2,476 (99.92%)** | `left_only=0, right_only=0`; 2 cosmetic diffs (`<mxl:font>` attr order in `CovEmbeddedSpreadsheetCells/Ext/Form.xml`; EDT-default `<height>1</height>` in `Ext/ClientApplicationInterface.xml`) | PASS |
| `1c-fixtures 8.5.1.1150` `XML → EDT →` **no provenance** `→ XML` | 2,976 | **2,973 (99.90%)** | `left_only=0, right_only=0`; 3 cosmetic diffs (same 2 + `PaletteColor`/`Bot` block order in `Configuration.xml`) | PASS |
| Managed form batch census (`8.3.27` Designer + `8.5.1` Designer + authentic EDT `2025.2.3+30`) | 3,016 | **3,016 / 3,016 (100.00%)** | 0 parse/emit errors | PASS |
| Production smoke: `БСП 8.5` (`БиблиотекаСтандартныхПодсистемДемо 3.2.1.356`, XML 2.21) `XML → EDT` | — | exit `0` | Complete conversion & verification (`477.1s` in `iter` build) | PASS |
| Production smoke: `БСП 8.3` (`БиблиотекаСтандартныхПодсистемДемо 3.1.11.466`, XML 2.20) `XML → EDT` | — | exit `0` | Complete conversion & verification (`552.2s` in `iter` build) | PASS |

## 2. Three-Way Authentic EDT `2025.2.3+30` Oracle (`#358`)

Because Eclipse/EDT rejects `#` characters in workspace paths, the 4 `#`-named
`CommonForms` were excluded when importing `1c-fixtures 8.3.27` into authentic
`1cedtcli.exe` (`2,470` files total; `ibcmd-rs` itself handles all `#`-named
forms without restriction).

| Oracle Comparison | Total Files | Byte-Identical | Breakdown | Status |
| --- | ---: | ---: | --- | --- |
| Authentic EDT `2025.2.3+30` project → `ibcmd-rs EDT → XML` vs original `input_xml` | 2,470 | **2,458 (99.51%)** | `left_only=0, right_only=0`; 12 semantic-equivalent differences introduced by EDT's own import (`scriptVariant` default, `LoadTransparent` on `Ref=0`, `DynamicListTableExtension` on 2 plain tables, `WebSocketClient` placement, LF on `unknown/Interfaces/`) | PASS |
| Authentic `1cedtcli.exe export` on EDT's own imported project vs `1cedtcli.exe export` on `ibcmd-rs`-generated EDT project (without `.ibcmd-provenance`) | 2,058 | **2,055 (99.85%)** | `left_only=0, right_only=0`; 3 differences (`CovEmbeddedSpreadsheetCells` font attr order; 2 plain tables where `ibcmd-rs` preserved native plain-table shape more faithfully than EDT's own import) | PASS |

## 3. Direct EDT Import (`#555`) End-to-End & Benchmarks

All direct EDT imports below ran on **provenance-stripped** pure typed EDT
projects (`.ibcmd-provenance` removed) and were followed by native
`ibcmd.exe config apply --force` and native `ibcmd.exe config export`.

| Corpus & Target | Command / Mode | Wall Time | Peak RSS | Native Apply + Export vs Original `native/` | Direct vs Two-Step Native Export |
| --- | --- | ---: | ---: | --- | --- |
| `1c-fixtures 8.3.27` — File `.1CD` | `infobase create --import <edt> --source-format edt --source-profile edt-2025.2.3-xml-2.20` (strict `--verify`) | **28.7 s** | — | **2,477 / 2,478 (99.96%)** (`right_only=ConfigDumpInfo.xml`, `different=Ext/ClientApplicationInterface.xml`) | — |
| `1c-fixtures 8.3.27` — MSSQLServer | `infobase config import --source-format edt --source-profile edt-2025.2.3-xml-2.20` (strict `--verify`) | **25.3 s** | — | **2,477 / 2,478 (99.96%)** (`right_only=ConfigDumpInfo.xml`, `different=Ext/ClientApplicationInterface.xml`) | — |
| `1c-fixtures 8.5.1.1150` — Two-step baseline (File `.1CD`) | `convert edt→xml` (142.7 s) + `infobase create --import <xml>` (0.6 s) | **143.3 s** | 123.9 MB (import step) | baseline | baseline |
| `1c-fixtures 8.5.1.1150` — Direct EDT (File `.1CD`) | `infobase create --platform 8.5.1.1150 --import <edt> --source-format edt --source-profile edt-2025.2.3-xml-2.21` | **57.2 s** (**2.5× faster**) | **197.5 MB** | **2,975 / 2,976 (99.97%)** (`right_only=ConfigDumpInfo.xml`, `different=Ext/ClientApplicationInterface.xml`) | **2,976 / 2,976 (100.00%)** (only `ConfigDumpInfo.xml` timestamps differ) |
| `1c-fixtures 8.5.1.1150` — Direct EDT (MSSQLServer) | `infobase config import --platform 8.5.1.1150 --source-format edt --source-profile edt-2025.2.3-xml-2.21` | **49.9 s** | **193.9 MB** | **2,975 / 2,976 (99.97%)** (`right_only=ConfigDumpInfo.xml`, `different=Ext/ClientApplicationInterface.xml`) | **2,976 / 2,976 (100.00%)** |

### Notes & Remaining Follow-Up Scope
- **PostgreSQL**: shares the identical `prepare_edt_import_stage` preflight and
  `import_config` dispatch path in `src/infobase.rs` and `src/infobase_create.rs`
  (verified by unit tests in `src/postgres_infobase.rs` and parser/integration
  tests in `tests/direct_edt_import.rs`).
- **Fail-closed preflight**: `tests/direct_edt_import.rs` proves that malformed
  EDT projects fail with the offending file path before opening `.1CD` (0 bytes
  changed, no `.ibcmd-rs.bak` created) and before creating a new infobase.
- **Follow-up**: EDT extension project import (`--extension --source-format edt`)
  and full ERP UH (`140k+` files) live benchmarks are tracked separately.
