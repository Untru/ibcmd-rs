# File registry verification for #816

## Inputs

Windows x64, native 8.3.27.2342, demo BSP 3.1.11.309 (DT SHA-256 `e098722c6d15af741ebf22a43486ae9ae5993e94f1407121fd353c6d062207de`). The original 8.3.27.2214 and 3.1.12.297 combination was unavailable. The same public [VAExtension 1.29](https://github.com/Pr-Mex/vanessa-automation/releases/download/1.2.043.28/VAExtension.1.29.cfe) has SHA-256 `fc557bb23371a37dbe22a7a7a83e28f6db75b57f87e8802028cf1f90c4e00605`.

## Reproduction

Restore the demo DT with native `infobase create --create-database --restore=<dt> --locale=ru_RU --db-path=<dir>`. In that isolated file database, use the demo administrator for native `infobase config load --extension=VAExtension --force <cfe>`, `config apply --extension=VAExtension --force` and `config export --extension=VAExtension <reference>`. Keep the two bundled extensions installed.

Run `ibcmd-rs infobase config export --db-path=<dir> --extension=VAExtension --platform=8.3.27.2342 --no-prompt <actual>` on the closed database. At a0fcf9fef the result was `_EXTENSIONSINFONGS: unsupported extension registry layout`. With this change the exit code was 0. All 84 relative paths and file contents matched including ConfigDumpInfo.xml. The SHA-256 of the .1CD was unchanged (`1be1570feeda8ba2616be1b59de9af3a1e7dab4499549cd8fb958a01228e7881`). These hashes identify this run. Reinstalling can generate new identifiers.

The SHA-256 of the sorted UTF-8 manifest was `be8f2e104b3344d940654a106587d2b3c1bd15d1e3826b54a137b828425c2ff4` on both sides. Sort by case-sensitive relative POSIX path and concatenate lowercase SHA-256, two spaces, path and LF per file.

## Measurements

Both registries have the ten original fields followed by `_DATASEPARATIONUSE2858` (non-null Boolean) and `_FLD2683` (nullable numeric 7,0). Record width grows from 578 to 584. The next registry is empty. The three live rows have disabled separation and a present zero. The clean test constructs these descriptors and a synthetic record without copying demo payloads.

One neighbouring extension has the distributed-use flag and a single empty dbStruFinal marker named by its physical ID. The selected extension is local. Its active configinfo header is `{216,0,{80314,0}}` and its native XML declares Version8_3_14. This measurement concerns reading an applied extension only.
