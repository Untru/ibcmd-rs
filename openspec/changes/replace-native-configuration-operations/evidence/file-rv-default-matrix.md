# Native File row-version/default matrix

This is a native measurement for #817, not candidate acceptance. No production
parser, migration guard or encoder changed. Tasks 3b2b, 4a, 4b, 6b and 8a remain
open. Source: `f01a8a03274016721125e17fc1e6f23d04adfa53`.

## Inputs and commands

The retained clean-room native 27 seeded database contains three hierarchical
catalog records, two tabular-section records and one scalar control-catalog
record. Its SHA256 is
`2825018be34981bfae2c1bbdeae490b5c59babc90991bfa270d4b734e0595f6f`.
Export from a disposable copy supplied the exact initial XML, rather than the
retained lab's later source. Export left the copied database bytes unchanged.

Native versions and executable SHA256:

| Platform | `ibcmd.exe` SHA256 |
| --- | --- |
| 8.3.27.2214 | `11c77778927faef858fa4ab544ed627b9b6824a623ee7e5d6e6d5a0cf732d02b` |
| 8.5.1.1150 | `61abac6d105bdcf7b3f5ffbdb9f83eaf7decc9dc457203d7a90c105c1ee57e1a` |

The existing read-only FileDb probe and single-leaf ordered-index probe were
reused unchanged; their exact sources/binary hashes are in the manifest. No new
record or index codec was introduced. The FileDb reader decodes every application
record and verifies every index through the existing production reader.

Each platform has a new disposable base and unique native working directory.
All artifacts and temporary/cache files are on the laboratory disk. Native
processes ran hidden and terminated. No directory cleanup was attempted.

```text
ibcmd infobase config export --db-path=<copy> --data=<new-context> <exact-source>
ibcmd infobase config import --db-path=<copy> --data=<new-context> <changed-source>
ibcmd infobase config apply --db-path=<copy> --data=<new-context> --dynamic=disable --force
```

For 85, the exact synthetic source was adapted to XML 2.21 and compatibility 8.5.1.
The startup receipt path was redirected into the new lab. Native create/import/
apply was followed by ordinary native object writes using the retained synthetic
seed module. The initial counts are again three main, two section and one control.
Per-command source hashes and complete native CONFIG generations are retained.

## Observed rules

Both root tables widen String 12 to 30 in **one** apply. Each table independently
starts its regenerated RV sequence at zero. This follows actual row cells,
not an inference from data-object headers. Four decoded words below are
little-endian u32 values; the wire RV contains 16 bytes, comprising two 8-byte
portions. Data-object header words are recorded separately.

| Platform / root record | Source RV words | Target RV words |
| --- | --- | --- |
| 27 control C001 | `[1,3,1,3]` | `[1,0,1,0]` |
| 27 main F001 / I001 / I002 | `[1,0,1,0]` / `[1,1,1,1]` / `[1,2,1,2]` | same three values |
| 85 control C001 | `[1,3,1,3]` | `[1,0,1,0]` |
| 85 main F001 / I001 / I002 | `[1,0,1,0]` / `[1,1,2,0]` / `[1,2,1,2]` | `[1,0,1,0]` / `[1,1,1,1]` / `[1,2,1,2]` |

For example, target ordinal 0 is exactly
`01000000000000000100000000000000`, and ordinal 1 is
`01000000010000000100000001000000`. The manifest binds every source/target
RAW_HEX and decoded words to the stable binary identity, code, source and target
physical record positions and per-table live ordinal. Each rebuilt records
object has header word4/word8 = 1/1; its word12, length and raw 24-byte header are
also retained. Physical page relocations are recorded, not normalized away.

The 85 ordinary touch first changes I001 from `[1,1,1,1]` to `[1,1,2,0]` and
its table header word4 from 1 to 2; widening resets both RV portions and the
new records-object counters. After deleting I001 and ordinarily creating A000,
physical live slots are `[1,2,3]`, primary-ID index order is `[1,3,2]`, and code
index order is `[2,1,3]`. The next two-table widening assigns A000 in physical
slot 2 `[1,1,1,1]`, replacing its native-created `[2,0,2,0]`. Thus this measured
rebuild follows physical live-record traversal separately in each table.

The 85 populated defaults agree with the retained 27 measurement:

- Applicable new root and section Date cells are exactly seven zero bytes.
- The item-only Date is NULL on the folder and zero7 on items.
- New Boolean cells are false.
- Existing nonempty Date bytes `20240229123456` survive add, ordinary write,
  both widenings and deleted-slot reuse.
- All common scalar values, binary identities and section ownership survive.
- Import staging, body-only module application and no-stage repeat preserve
  complete application-table facts where no structural/data operation applies.

This agrees with the existing `regenerated_row_version` encoding, which produces
two little-endian pairs `(1, ordinal)`. The existing cross-table refusal and its
test remain unchanged. Removing it requires a separate generated failing test,
candidate comparison without native executables and independent review.

## Receipts and limits

Laboratory run: `file-rv-oracles/matrix-62b591b46b`.
`file-rv-default-matrix-manifest.json` (SHA256
`9359fac286a77785c3b565acf59d2aaba60fecb4cea8c7869710a98f639272b6`) records exact source/binary/probe hashes,
four 27 and fourteen 85 immutable snapshots, complete raw/typed application rows,
field/index schemas, raw index objects, ordered keys, headers and per-row RV
transitions. `comparison.json` has 13 passing assertion groups; its SHA256 is
`08e0d9f31b93c15d88cc2e1634b1307a1aeada4cb824416b4f5150bfcf92b06d`.
The retained area is about 2.52 GB, below the 6 GB budget; minimum observed free
space exceeds 112 GB. Existing native snapshots and the historical source were
checked independently: 13 retained database hashes and 11 pinned evidence
artifacts match, with no missing files. The later report has subsequent writer
audit notes and a separately recorded hash difference.

One excluded first 85 attempt exposed a harness bug: implicit Windows text
decoding corrupted Unicode path keys, and the shell continued after the failed
preparation assertion. That startup may have overwritten the old unpinned
`result-seed.txt` service receipt. No historical hash exists for that marker;
its historical immutability is **not proven**. Its current hash and modification
time, the excluded run and exact commands are retained. Historical databases,
source and pinned probe artifacts pass the separate audit; no command used,
wrote or deleted the old native cache. The corrected 85 run uses a fresh base/
cache, explicit UTF8, checked exits and source/path/profile preflight. A separate
unknown-mode probe from the exact initial seed module is retained as a failure;
the later synthetic reuse module was installed through a checked body-only apply.
Neither failed probe contributes positive measurements.

The native matrix covers these catalog/control/section shapes. It proves no
candidate execution, unrelated metadata families, every File revision, arbitrary
RV transaction history or recovery/overflow rule. All #817 acceptance outside
this measured subset remains open.
