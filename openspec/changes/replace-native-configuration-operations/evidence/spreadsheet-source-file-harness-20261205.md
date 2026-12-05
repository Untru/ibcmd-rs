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
and 8.5.1.1529. Cell counts/content are identical; the latter root includes
the independent native fixture's palette namespace declaration:

| Profile/state | Rows | Cell-text bytes | XML bytes | XML SHA-256 |
|---|---:|---:|---:|---|
| 27 baseline | 4500 | 9213965 | 10302589 | `9db7123141012e9533df8b39569d78589ea7a27329de59dd892bb106532aac43` |
| 27 edited | 4500 | 9216000 | 10304624 | `f65369ccbc910d8076df0f73ec272745a78b58b0ae6fddfd688de08fca4b6d43` |
| 85 baseline | 4500 | 9213965 | 10302644 | `536e3bf1534d657ef53468e71282478c0d2b9acb07f2ce58bdaab7f2bc4f89e9` |
| 85 edited | 4500 | 9216000 | 10304679 | `811f7dde253abcece80c645bd222161ca21ad543ee7aab1efce0cbdea1db7ebd` |

Only the body path differs between the two independently authored source
trees. The verifier compares every XML node, attribute, namespace-qualified
name, ordered child and leaf text against the authored document. Symmetric
insignificant layout whitespace handling does not remove semantic fields.
A genuine leading XML 1.0 UTF-8 declaration is required (optional BOM);
other processing instructions, comments or declarations cannot disappear
from the structural comparison.
This is a **semantic** body equality assertion, not a byte-parity gate:
exact canonical-byte agreement is recorded separately because the public
large-body export has not yet been executed. All other source files must
match authored bytes exactly. The independently declared four
ConfigDumpInfo identity/parent/version-presence triples (top-level,
versioned) must match. Each of the four generations is bound to the actual
stored `versions` row for that exact view. The parser admits the complete
counted writer envelope (the four object identities plus the first global
generation and all three required `root`, `version`, `versions` service pairs),
checks count, pair order of the first generation, UUID syntax, duplicate
names, full consumption and UUID little-endian generation rendering.
The effective view uses the selected physical row query. That legacy
File reader folds the completed stage even without `--main-configuration`;
it is **not** an active-only reader. The active configuration is instead
attested through public `config save --db` and `cf extract versions`, which
retain the stored packed bytes (`write_rows_cf_with_policy`) and produce
the exact selected raw and plain payloads. Their complete DEFLATE must agree.
The complete deterministic active CF and its raw versions must be identical
before and during staging; the applied active CF must contain the same raw
version generation as the effective stage and differ from the previous
baseline, and the restored-and-reapplied active CF must equal the applied
one. The separate Rust integration test additionally compares every actual
active CONFIG row/header during staging, exact applied body/version parts
and empty ConfigSave following each apply. There is no `--db` export flag.
The body
generation alone must advance, all three unrelated source generations must
remain exact, published versions must equal the staged versions, and the
recovered CDI and stored versions bytes must equal the settled originals.

The live matrix additionally reads the exact selected physical `.0` row
via the public `mssql-dump-config --file-infobase` reader (no SQL server or
subprocess), validates its complete raw-DEFLATE stream, verifies plaintext
exceeds 8 MiB, and checks the retained language tuple and expected counts
of long/changed text. This is an additional physical size/framing witness;
full row semantics are proven by the public XML readback, not by substring
counts. Raw hashes, lengths and both XML/canonical hashes are recorded.
The selected reader's exact logical-row closure for `.0` includes its owner
descriptor, as documented by `expand_selected_file_names` and
`expands_selected_file_names_with_module_pairs`. File's `OfflineRows::read`
assembles a stored row's parts before exposing one complete logical part 0;
`dump_table_row_bytes` publishes that exact name, path and byte length. The
proof requires both known identities, each exactly once with part number 0,
the exact `Config/<name>__part0.bin` path, and positive complete matching
lengths. `versions` has just one actual row in this fixture. Unknown,
missing, duplicate or malformed rows are errors. The descriptor is also
completely inflated and its entire authored CommonTemplate brace record
must match `{1,{4,<header>,0},0}` (`CommonResourceDescriptor`,
`Header::to_brace`, `TEMPLATE_TYPES`), with the exact declared UUID/name,
SpreadsheetDocument type 0, empty synonym/comment and reserved fields.
Its packed/plain hashes must remain exact through the body edit and
recovery; only the selected `.0` is decoded as MOXCEL. The actual dump root
must contain exactly `manifest.json` and `Config`, and `Config` must contain
exactly the expected part-0 files. Every expected path must have the right
type, no link/reparse point, and a bound identity before and after reading;
an unreported file or directory also refuses the proof.
The compact receipt retains selected report header facts and hashes before
validation so a failing row's identity remains auditable after cleanup.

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
Each readback checks the same image identity and complete file hash before
and after. The original settled image and its exact staged backup remain
bound and unchanged after repeat and restored-copy replay. This witnesses
the authored metadata/source census, selected body and version rows, and
whole-image nonmutation during read/repeat/replay; it does **not** claim an
independent before/after semantic census of unrelated physical File tables
or all hidden service rows across the actual apply mutation.

The runner records compact receipts and inventory outside each disposable
case, verifies no reparse points/links or active process, and removes only
the inventoried direct child of its own manifest directory. It registers
the case before preparing scratch, binds saved identities for DB, restored,
temporary, data, source, export and raw output directories, and uses
`lstat` for absence, including dangling links. Every bound image and backup
file identity is rechecked immediately before execution; only an expected,
successful own create/import/apply operation permits the corresponding
image or backup to be rebound. A read and the no-op repeat cannot. Before
whole-case removal, both the saved directory/file identities and complete
direct-child census are verified, including after the idle-process guard.
Partial owned preparation is inventoried and cleaned only while the
registered paths remain bound or absent; unknown occupants, unbound
outputs or changed registered identities leave the entire case untouched
and explicitly record incomplete cleanup. A failure or
incomplete cleanup stops subsequent cases; native source operations are
never attempted. The 2 GiB allowance is a conservative test budget, not a
production limit or measured footprint; actual removed bytes/free space
are recorded. No raw body, database, or generated XML tree enters Git.

## Preparation checks

- RED: `python -B tools/test-own-spreadsheet-source-file.py` before the
  verifier existed (missing harness module).
- GREEN: the same command, **18 tests passed**. Rejection checks cover
  missing/wrong rows, duplicate index, changed text, language/format/group
  settings, unknown attributes/elements, malformed XML, unrelated source
  drift, missing/extra files, truncated/concatenated/trailing DEFLATE,
  plaintext overflow, wrong raw text counts/language and undersized body.
- Review-fix RED: four additional tests failed before the full CDI/raw
  binding, exact metadata-generation delta and custody helpers existed.
  GREEN: full parent/version-presence triples and mismatched stored version,
  malformed count/duplicate/tail, unrelated generation changes, dangling
  directory entries, substituted saved identity, and partial preparation
  cleanup/refusal. All tests use in-memory values or mocked filesystem
  calls; no database or actual deletion occurs.
- Second review RED: a leading arbitrary PI, a non-UTF-8 declaration and
  a missing required service entry (with consistent adjusted count) were
  accepted before the fix, and the registered-identity verifier did not
  exist. GREEN: all are refused, saved image identity and unexpected
  direct-child drift are rejected, and simulated partial failure with a
  replaced registered directory cannot reach the deletion helper.
- Profile-specific root palette namespace positive and rejection controls
  reflect the independently pinned 1529 native source.
- Selected-owner verification RED: the new exact-closure test failed
  before the manifest verifier existed. GREEN: both expected rows and the
  singleton versions row are accepted; missing/extra/duplicate row, wrong
  identity/path/part/length and subprocess census are refused.
- Follow-up RED: the two exact raw owner/artifact tests failed before the
  new verifier functions. GREEN: complete authored descriptor, and mocked
  actual root/Config census are accepted; incorrect UUID/name/type/header,
  changed comment, trailing body/DEFLATE, missing/extra actual files and
  linked root, manifest, table or data file are rejected.
- Full generated source and independent expected-source verification for
  both profiles and both states completed in memory, without an infobase.
- `git diff --check` passed. No claim of native parity or of a successful
  live File cycle is made; the two exact-profile live receipts remain due.

## 2026-12-05 selected-row correction (actual partial RED)

The corrected sealed b6d7672a6dafe93e3dc9044085105aa591de945d binary,
SHA-256 `6917c07b77063c391f393fbd985379175a63e575a5efe297bc326fd909b2dc60`,
with the reviewed script SHA-256
`ce1e5a6b1e613f55ccea8d877e5617bfbab534e2aa246c8d90b6004e1241189f`,
successfully created, imported, applied and exported the 27 fixture. The
baseline export contained all 4500 rows, 9,213,965 cell-text bytes and
10,302,589 XML bytes exactly (SHA-256
`9db7123141012e9533df8b39569d78589ea7a27329de59dd892bb106532aac43`),
with the complete CDI/versions proof and all three unrelated files exact.
The selected `versions` and selected body dump commands also exited 0;
the harness then refused with `raw row identity differs` because its old
assertion expected every selected row to be the body. The raw report
content was removed during successful case cleanup, leaving its SHA-256
`03ec8e2ea1fc1ea791b5bbccc2537852a10500ce627357cd56bb57132a7239f4`.

The complete compact run receipt SHA-256 is
`d761302a63aad8b93420c5f39202c6b06492a6fbb0ad917abb602971db38d45c`.
Cleanup removed 20 files / 38,035,952 bytes, verified the exact owned
directory absent, and recorded free space 264,584,560,640 to
264,622,055,424 bytes. The 85 case was not attempted. The exact selection
closure is independently determined by the existing product reader
source, not by guessing the omitted report fields. The corrected in-memory
verifier checks both entries rather than discarding an unexpected row;
both complete own lifecycle runs still remain due. No live commands were
run while preparing this correction.

## Complete live File result — 2026-12-05

The reviewed final harness SHA-256 is
`c9b2ba07673bd4545a15b47d0fd9c83ca8390b57854175102749b5e14072b65b`;
the authored raw descriptor and artifact census tests pass (18/18), and the
product binary remains the clean `b6d7672a6dafe93e3dc9044085105aa591de945d`
seal above. Both exact platform profiles passed every cycle step, including
initial import/apply, retained edit, complete staged and active source and
raw rows/versions, active CF unchanged during staging, repeated application,
backup recovery and reapplication. No native executable or SQL backend was
used. Four canonical public XML outputs per profile were byte-exact against
the independent authored expectations (not regenerated from a product export).

| Profile | Result | Text bytes before / edited | Packed body bytes before / edited | Inflated body bytes before / edited | Complete run manifest SHA-256 |
|---|---|---|---|---|---|
| 8.3.27.2214 | 26/26 | 9,213,965 / 9,216,000 | 29,296 / 29,270 | 9,411,417 / 9,413,452 | `fb16e92009a0a52245c7cd48d8ee0fa151facc4791e40198bfe583a150be47f4` |
| 8.5.1.1529 | 26/26 | 9,213,965 / 9,216,000 | 29,297 / 29,271 | 9,411,417 / 9,413,452 | `2b431e167af2110b11e1d3c7223d0d7d95e8d95d26820eda6a1d3557ae5ff287` |

The exact compact manifests are in lab runs
`own-spreadsheet-source-file-4a57f456a93b40d388251f58ac5a9fe9` and
`own-spreadsheet-source-file-9defd89b56f74017b0840b3751a33a83`. Their
`complete`, case `success`, zero native invocation and cleanup flags and
absence of the exact owned scratch directories were independently verified.
Cleanup removed 61 files and 76,380,043 bytes on 27, then 61 files and
76,385,585 bytes on 85; F free before/after was 264,555,675,648 /
264,632,164,352 and 264,555,622,400 / 264,632,111,104 bytes. Only compact
manifest evidence remains. This proves the ordinary File route on both
profiles; SQL high-expansion cycles and broader representation frontiers
remain separate acceptance work.
