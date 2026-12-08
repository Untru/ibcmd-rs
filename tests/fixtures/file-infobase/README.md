# File infobase fixtures (#372–#375)

Written by 1C:Enterprise 8.5.1.1150 (`ibcmd`, Linux x86_64) on 2026-10-21;
the `.1CD` files are gzip-compressed (`gzip -9 -n`).

| File | How it was made |
|------|-----------------|
| `empty.1CD.gz` | `ibcmd infobase create --db-path=empty --create-database` — an infobase with no configuration (`CONFIG` holds no row). |
| `ru-empty.1CD.gz` | `ibcmd infobase create --db-path=ru-empty --locale=ru_RU --create-database` (run with `LANG=ru_RU.UTF-8`): the `ru_RU` collation. |
| `en-empty.1CD.gz` | Clean-room empty File infobase created using 8.5.1.1529 with explicit `--locale=en_US`. Physical root en_US, no active or staged configuration and no user or application records. Uncompressed SHA-256 `2de3bc3e2fd1b899f1b9b27e187de1134686c6d6d07b5bd22106d3cf5a3d5629`. |
| `de-empty.1CD.gz` | `ibcmd infobase create --db-path=de-empty --locale=de_DE --create-database`: a collation ibcmd-rs does not write. |
| `tiny-source/` | The XML of `empty` (`ibcmd infobase config export`) with one common module added by hand (`ФайловаяБазаПроверка`, own uuid and text). |
| `tiny.1CD.gz` | `ibcmd infobase create --db-path=tiny --create-database --import=tiny-source --apply --force`. |
| `tiny.cf` | 8.5.1.1529 (Windows): `ibcmd infobase config save --db-path=<tiny> tiny.cf` of an infobase made from `tiny-source` as `tiny.1CD.gz` is. |
| `tiny-xml/` | `ibcmd infobase config export --db-path=tiny tiny-xml` — what the export of `tiny` must reproduce byte for byte. |

The format evidence these files back is in
`openspec/changes/add-file-infobase-backend/evidence/1cd-format.md`.

| Fixture | How it was made |
|---------|-----------------|
| `empty-xml-8.5.1/` | 8.5.1.1529 (Windows, interface language Russian): `ibcmd infobase create --db-path=e --create-database`, then `ibcmd infobase config export --db-path=e empty-xml-8.5.1` (#469). The uuids are drawn anew at each export. |
| `empty-xml-8.3.27/` | 8.3.27.2214 (Windows, Russian): `1cv8 CREATEINFOBASE File=e`, then `1cv8 DESIGNER /F e /DumpConfigToFiles empty-xml-8.3.27` (this build has no ibcmd). |
| `default-button-source/` | `tiny-source` with the БСП common form `ДополнительноеОписание` added (its module cut down to an empty handler): a command-bar button with `DefaultButton` `true`. |
| `default-button.1CD.gz` | 8.5.1.1529 (Windows): `ibcmd infobase create --db-path=db --create-database --import=default-button-source --apply --force`. |
| `default-button-xml/` | `ibcmd infobase config export --db-path=db default-button-xml` (8.5.1.1529): the default button is written with `ButtonImportance` `Main`. |
| `compat81-mixed-case.1CD.gz` | 8.3.27.2214 (Windows, full server distribution with `ibcmd.exe`, `ru_RU`): `ibcmd infobase create` + `config import` of clean-room `corpus-legacy-compat81-configuration` (`CompatibilityMode=Version8_1`) + `config apply --force`. After applying a `Version8_1` configuration, native 1C stores system tables in mixed case (`Config`, `ConfigSave`, `Params`, `Files`) in the single-part 6-column layout instead of uppercase 7-column (`CONFIG`, `CONFIGSAVE`, `PARAMS`). |
| `compat81-mixed-case-xml/` | `ibcmd.exe infobase config export` (8.3.27.2214 server distribution) of `compat81-mixed-case.1CD.gz` — native expected XML tree outside `ConfigDumpInfo.xml`. |
