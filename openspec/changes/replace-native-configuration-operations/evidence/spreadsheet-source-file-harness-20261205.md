# Public File retained large SpreadsheetDocument harness (#817 6d-B2.8)

This is a **source-only preparation checkpoint**, not a completed platform or
FileDB acceptance run. It adds `tools/own-spreadsheet-source-file.py` and an
in-memory negative-control suite. No native platform, SQL, Cargo, or infobase
command was executed during preparation.

## Independently authored source

The fixture pin is `0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`. Each profile uses
its existing empty XML scaffold and the public generated Coverage
`CovModernSpreadsheetTemplate` descriptor (UUID
`72ddf1cf-a0a8-5901-a9bd-b11683e64a56`). The body is generated, not copied from
Coverage or an actual export. Its one-column, ordinary 4500-row grammar is
the exact cohort of `authored_spreadsheet_patch_crosses_legacy_eight_mib_limit`
in `crates/ibcmd-compiler/src/compiler/bodies/mxl_native.rs`. Cell zero is
initially `Previous cell`; all other cells are 2048 ASCII `x` characters.
The retained edit changes only cell zero to the same 2048-character text.

The language is `ru` for both current/default, code and description are
`Russian`, and the only default format has width 72. The canonical
`vgRows=0`, ordered row elements, format placement and namespaces follow
`render_moxel_spreadsheet_xml` in `crates/ibcmd-moxel/src/lib.rs`. The fresh
MOXCEL language framing is explicitly defined by
`MoxelLanguageWriteProfile::ConfigurationXmlImport` in `ibcmd-schema` (0,0).
The existing Rust test separately measures historical language flags and a
compressed body over 8 MiB; this public harness does not forge either.

In-memory construction/verification used both exact profiles 8.3.27.2214
and 8.5.1.1529 and produced the following identical body counts/hashes:

| Source state | Rows | Cell-text bytes | XML bytes | XML SHA-256 |
|---|---:|---:|---:|---|
| Baseline | 4500 | 9213965 | 10302589 | `9db7123141012e9533df8b39569d78589ea7a27329de59dd892bb106532aac43` |
| Edited | 4500 | 9216000 | 10304624 | `f65369ccbc910d8076df0f73ec272745a78b58b0ae6fddfd688de08fca4b6d43` |

Only the body path differs between the two independently authored source
trees. The verifier compares every XML node, attribute, namespace-qualified
name, ordered child and leaf text against the authored document. Symmetric
insignificant layout whitespace handling does not remove semantic fields.
Exact canonical-byte agreement is recorded separately. All other source
files must match authored bytes exactly; the independently declared four
ConfigDumpInfo identities and complete hierarchy must match, and the
active ConfigDumpInfo must be unchanged during staging.

The live matrix additionally reads the exact selected physical `.0` row
via the public `mssql-dump-config --file-infobase` reader (no SQL server or
subprocess), validates its complete raw-DEFLATE stream, verifies plaintext
exceeds 8 MiB, and checks the retained language tuple and expected counts
of long/changed text. This is an additional physical size/framing witness;
full row semantics are proven by the public XML readback, not by substring
counts. Raw hashes, lengths and both XML/canonical hashes are recorded.

## Execution contract (pending)

Run first without `--execute` to check the exact sealed binary identity and
checkout pin. Execution requires both `--execute --confirm-owned-targets`.
For example, with values set to the independently sealed candidate:

```powershell
python -B tools/own-spreadsheet-source-file.py --binary $candidate --binary-sha256 $sha --commit $commit
python -B tools/own-spreadsheet-source-file.py --binary $candidate --binary-sha256 $sha --commit $commit --execute --confirm-owned-targets
```

`--fixtures` may point to a separate read-only checkout at the exact pin,
and `--profile` restricts execution to one of the two supported cases.
There is no user-supplied database path. Each case creates its own unique
F-lab directory, requires 20 GiB reserve plus 2 GiB case allowance before
starting, and runs only the sealed ibcmd-rs executable with PATH empty and
its temporary directory within that case. It verifies create, initial XML
import/apply/export, edited active/staged separation, apply, export,
no-stage repeat (unchanged image SHA-256), the exact staged recovery backup,
and restored-copy reapply/export/physical readback. Neither the actual
baseline export nor a previous actual tree is used to author the edit.

The runner records compact receipts and inventory outside each disposable
case, verifies no reparse points/links or active process, and removes only
the inventoried direct child of its own manifest directory. A failure or
incomplete cleanup stops subsequent cases; native source operations are
never attempted. The 2 GiB allowance is a conservative test budget, not a
production limit or measured footprint; actual removed bytes/free space
are recorded. No raw body, database, or generated XML tree enters Git.

## Preparation checks

- RED: `python -B tools/test-own-spreadsheet-source-file.py` before the
  verifier existed (missing harness module).
- GREEN: the same command, **5 tests passed**. Rejection checks cover
  missing/wrong rows, duplicate index, changed text, language/format/group
  settings, unknown attributes/elements, malformed XML, unrelated source
  drift, missing/extra files, truncated/concatenated/trailing DEFLATE,
  plaintext overflow, wrong raw text counts/language and undersized body.
- Full generated source and independent expected-source verification for
  both profiles and both states completed in memory, without an infobase.
- `git diff --check` passed. No claim of native parity or of a successful
  live File cycle is made; the two exact-profile live receipts remain due.
