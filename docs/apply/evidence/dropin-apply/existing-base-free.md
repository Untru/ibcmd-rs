# Existing SQL Server target, full XML stage and apply (Refs #415)

## Reproduction

The source is the BSP 3.1.11.309 demo DT used for #745, SHA-256
`e098722c6d15af741ebf22a43486ae9ae5993e94f1407121fd353c6d062207de`.
The native executable on Windows is 8.3.27.2342, SHA-256
`38f37715535cea530e58d5ba2e7e072c184b61b12f3e903ac290b299cf39fd38`.
SQL Server 2025 ran locally with integrated authentication. Certificate trust
was scoped to the individual loopback connections.

The [original S1 run](s1-acceptance.md) used 8.3.27.2214, 12,198 files
and two copies of a **single native stage**, including identical timestamps
and generation UUIDs. The original backup and executable were unavailable.
This run uses 12,179 files and independently populated stages.

1. Restore the DT with native `infobase create --create-database --restore=<dt>`,
   export the configuration as Administrator and take a checked COPY_ONLY backup.
   Each restore starts with 9,825 physical Config rows (9,822 names) and empty ConfigSave.
2. Set `DDL_NATIVE_TREE` to the absolute path of the export from step 1.
   Run `python scripts/restructure-lab/edit_cases_s2.py <out> <case>`
   separately for b1 and c1, with a different output directory for each.
   Overlay each stage onto a separate full copy. In b1 six descriptors lose
   eleven attributes and gain two. In c1 five descriptors widen six strings.
3. On separate native restores use `infobase config import files --partial`
   with the generated file lists. This produces 10 and 8 rows respectively.
   Apply with `--dynamic=disable` and export. A separate native **full** b1
   import rejects invalid paths and leaves 9,813 staged rows. That clone
   is excluded from all subsequent operations.
4. On fresh restores run the Rust `infobase config import --base-free <tree>`
   with verification enabled. No native ConfigSave is copied. Compare the
   stage with the original and the corresponding native Config. Apply with
   `--force --dynamic=disable --recovery-backup=<unique-path>`.
5. Run `scripts/restructure-lab/compare_config.ps1 -A <native> -B <own> -ExactSummary`
   (4), native apply on the Rust twin (7), then native export and
   `scripts/restructure-lab/s1k/check8.py --exact-summary <native-export> <own-export>`
   (8). Keep timestamps and raw ConfigDumpInfo.xml in the verdict.

## Before the change

At `c811e9af8` b1 stops before publication on four forms. The native
partial import preserves their physical bodies. Its export projects seven
paths to `1/0:<uuid>`, each independently matched to a removed attribute of
that owner. Five further forms change dynamic list paths and field order.

For c1 the Rust apply succeeds and the platform requires no update.
Check 4 finds 9,823 unmatched rows on **each** side. Per-column counts
are FileName 0, PartNo 0, Creation 9,823, Modified 9,823, Attributes 0,
DataSize 2,502 and BinaryData 2,535. Of these rows 7,288 differ only in time.
Check 8 finds only ConfigDumpInfo.xml different. All 9,819 configVersion
values change. Removing only these attribute values gives identical XML.

After assembling physical parts by name and number, 2,532 compressed bodies
differ, 141 only in compression. The 2,391 inflated differences comprise
three Catalog and two Document descriptors, versions and 2,385 other bodies.
The latter are 1,938 modules, 436 forms, six Content, three Picture,
one Template and one StandaloneConfigurationContent.

Recompiling the **unchanged** export on another fresh restore reproduces
the same 2,385 body changes plus versions. Only the five descriptors and
versions differ between that stage and c1. Both regenerate all 9,823
generation entries including the header. Relative to the pristine Config,
the native twins change only the descriptor generations plus the header,
root, version and versions (10 in b1, 9 in c1).

## Independent full stages

The unchanged control stages 9,825 rows from an empty ConfigSave. Every
column of every part equals the original Config, including the three parts
of one file and two of another. No generation changes. Stage time was 807.7 s.
The c1 stage took 862.7 s. These are elapsed times on a shared Windows host.
The additional export and exact post-write comparison have a real cost.

For c1 all five compiled descriptors match the native payloads byte for byte.
The stage and native Config differ by column in 0, 0, 8, 8, 0, 1, 1 rows in
the order above. Only versions differs after inflation. The set of nine
generation keys changed from the seed is identical on both sides. The Rust
stage retains both timestamps on root and version. Native apply updates
their timestamps. Both business-process flowcharts remain exact.

The first c1 apply refused a connection held by the comparison program's
SQL pool. Exiting that process and retrying the same stage succeeded in
80.7 s, leaving ConfigSave empty. Check 4 finds 8 of 9,825 unmatched rows in
each direction. Check 7 reports no update required. Check 8 finds 12,178 of
12,179 files identical. The only differing file is ConfigDumpInfo.xml. Its
five different configVersion values account for the entire byte difference.
Independent UUID generation and timestamps remain part of the strict verdict.

## Refusal controls

A foreign configuration UUID and a real manager module edit were applied
separately to copies of the failing b1 tree. Each refused publication and
left a one-row prior ConfigSave identical in all seven columns. A separate
SQL check ran the multipart guard against temporary tables. A five-byte body
split as three and two bytes with DataSize 5 on each part passed. Truncating
a trailing zero, replacing a byte at constant length, changing PartNo, changing
DataSize, dropping part zero and changing the case of FileName each raised
55006. The application still checks the prepared snapshot inside the write
transaction and verifies the counts and physical payloads after staging.

For b1 the full stage wrote all 9,825 parts in 754.1 s. Rust apply completed
in 64.9 s and emptied ConfigSave. Seven numeric paths in four forms match
the UUIDs of the attributes removed from their respective owners. Replacing
just those paths in the source recreates those four exported forms exactly.
All nine affected forms match the platform export. Check 4 finds 9 of 9,825
rows unmatched on each side. Check 7 reports no update required. Check 8
matches 12,178 of 12,179 files. The six changed configVersion attributes
in ConfigDumpInfo.xml correspond exactly to the six edited descriptor IDs.
The two exports match after masking just those attributes. This diagnostic
does not change the strict verdict. The later restriction on UseAlways
movement was tested on all nine captured form pairs and with synthetic
negative controls. Both writes were then repeated as described below.

## After apply and independent native control

All comparisons below use Config **after** apply, with 9,825 keys on each
side and no missing or extra keys. FileName, PartNo and Attributes always
agree. The only differing payload is versions.

| Pair | Creation | Modified | DataSize | BinaryData | Changed generation keys from pristine, left / right | Symmetric difference |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| b1 native vs Rust | 9 | 9 | 1 | 1 | 10 / 10 | 0 |
| c1 native vs Rust | 8 | 8 | 1 | 1 | 9 / 9 | 0 |
| c1 native vs second native | 8 | 8 | 0 | 1 | 9 / 9 | 0 |

For both Rust cases root and the flowcharts equal the pristine Config in all
seven columns. In all six snapshots (seed, two b1 and three c1) the inflated
versions map is 756,255 bytes with 9,823 entries in the same order. For
diagnosis only, substituting the original UUIDs at just the changed generation
positions reproduces every byte of the seed map. Re-encoding each unmodified
inflated map with `ibcmd_native_deflate::encode` reproduces its exact stored bytes.
Lengths are 339,980 for the seed, 339,991 / 340,003 for b1 and
339,990 / 339,990 / 339,989 for c1 (two native, then Rust).

The second native c1 uses a separate restore and the same partial import.
Check 7 again requires no update. Strict check 8 against the first native
c1 matches 12,177 of 12,179 files. Besides the same five IDs with independent
configVersion values, one DCS template has a Picture value without its ref
attribute (489,616 vs 489,728 bytes). The first native c1, both b1 exports,
the original tree and the Rust c1 export all have the same template hash.
The additional export difference has no corresponding Config body change.

Checks 4 and 8 remain open. No timestamp, UUID or reference from either
native twin is used to construct the Rust stage.

## Repeat after restricting UseAlways movement

Both cases ran sequentially on new restores with the same iter binary from
`26e06c155`, SHA-256
`183dd446b94b4aba78f214832f255f228f46ba9bcf900e366eaa13d66615317e`.
Each stage went from zero to 9,825 physical rows. Each Rust apply succeeded
and emptied ConfigSave. The per-column and generation counts above held on
both repeats, including exact root and flowchart retention. The seven path
substitutions in the four owner forms and all nine affected form files were
checked again against the native export.

| Case | Stage (s) | Observed logical reads, lower bound | Rust apply (s) | #4 unmatched per side | #7 native apply | #8 exact files |
| --- | ---: | ---: | ---: | ---: | --- | ---: |
| b1 | 988.5 | 531,448,732 | 136.6 | 9 | no update required | 12,178 / 12,179 |
| c1 | 1,001.3 | 553,496,416 | 56.7 | 8 | no update required | 12,178 / 12,179 |

Logical reads were sampled from the in-flight SQL staging request before
completion. The native apply / export times were 8.0 / 31.8 s for b1 and
14.0 / 19.7 s for c1. In both cases only ConfigDumpInfo.xml differs.
The affected IDs are exactly the six and five edited descriptors respectively.

## Review regressions

The subsequent changes to native prefix counts, key spelling and attributed
UseAlways fields were verified offline. The live SQL runs above used
`26e06c155`. Comparing the revised versions updater to that revision on the
six retained versions maps with each of the two edit sets gave 12/12 equal
inflated outputs outside the intended fresh UUIDs. The sets of updated keys
were unchanged. The revised path check restored 9/9 captured form pairs
byte for byte. Synthetic tests cover a counted prefix with a trailing body,
missing and extra inventory entries, a case collision and a projection
crossing an attributed field. No additional SQL run followed these changes.
