# SQL Server native configuration repair state machine — 2026-12-03 (#817)

## Oracle and custody

Both actual `ibcmd.exe` builds were measured against uniquely created and
restored disposable SQL Server databases. No production application data was
used. The structural case is the clean-room public combined Coverage from
fixture pin `5c77f42be7cf67ea5dace3d57ed7fff27e42cf00`; the settled/negative
case uses the previously generated compact Help fixture (about 7 MiB SQL
backup). Native executable and source CF hashes:

| Platform | native SHA-256 | Coverage CF SHA-256 |
|---|---|---|
| 8.3.27.2214 | `11c77778927faef858fa4ab544ed627b9b6824a623ee7e5d6e6d5a0cf732d02b` | `b349e31e366a82906705878560c489d7283f69e94054c16c26940497ab2f3aa9` |
| 8.5.1.1529 | `4dde71c1d061cc14c619255ec524b4ca8aca1f9bc38a92d1d766eb7d57721d20` | `025df5fe276c4ad1113d8e898074e4a44faa686a1d9a7955b78a5515c8a26565` |

Own initializer `24ad63dc92303be1a1f66e0ac45362da4853c95d` executable SHA-256
`96c2e3913f3f8af916b16ca7e4eb63587557c9f049a2e7224e1e1ca9e160518b`
created the independently measured empty native core. The exact native
`config load` created the stage. Each native apply was terminated only after
its own process emitted the observed structure/data progress (or the later
status observer actually saw a state); no recovery markers were constructed
for the interruption witnesses. Every replay restored a checksum-verified
backup under a fresh name, compared the complete physical row and catalogue
preimages, then removed only that verified owned database. Raw captures are
retained in the laboratory, not in Git.

## Native results: settled and genuine first-created generations

Each row below is measured independently with default, `--commit`,
`--rollback`, and `--fix-metadata` on both profiles (24 controls).

| Native preimage | Status | Result of each mode | Persistent effects |
|---|---:|---|---|
| Prepared, not yet started | 100 | repair/check/repeat exit 0 | Exact no-op; 72 core relations retained |
| Terminated on native structure progress | 100 | repair/check/repeat exit 0 | Exact no-op; 72 core relations and all exact `.new` clones/pending Files retained |
| Terminated on native data progress | 200 | repair/check/repeat exit 0 | Reset SchemaStorage to 100 and empty created generation; remove exactly 341 / 358 NG relations; every other retained physical row and core catalogue definition exact |

The first capture on 8.3 has 2,614 parts, the first capture on 8.5 4,382
parts. Each `.new` part is an exact stage clone, including Creation,
Modified, Attributes, DataSize, PartNo and payload. The published DBSchema,
main-schema declaration and DBNames mapping remain those of native create.
Status 200 rewrites DBNames storage compression and generation timestamp but
does not change its inflated 3,236-byte mapping. Native repair retains those
raw changed Params bytes and every Files record. Pending EDB owner/vector
and mobile service records are present, with the stage generation in the
names. The MobileVersions.datNEW and DBNames.Modified headers agree. The
native Node seed clock is exactly one second later in both captured SQL
states. Pending tables have measured partially generated seed records:
12 Node and 1 ScheduledJobs on 8.3; 14 Node, 1 ScheduledJobs and 1 Enum on
8.5. The pending scheduled-job activation stream is the exact 146-byte
default logical payload (SHA-256
`4e603da63b7bd1e8c82abf986f4e9cd673e9d1aa6a9de4083a249591d40beca5`);
container padding and element timestamps differ. There are no application
rows beyond these generated seeds. The physical pending PK page locks are on,
named indexes have page locks off, both have row locks on. The old native
core catalogue is 750 normalized records over 72 tables, 401 columns, 108
indexes, 155 index-column rows and 14 PK child objects, SHA-256
`c343dd3bef3da7826d3c9f0a2c710604817eab2920d234a2e65be6f88fd09e9a`
in both prepared and interrupted snapshots; the normalization changes only
database-default collation and known named/auto-generated native primary-key
names, excluding instance object IDs.

## Compact native controls (40 cases)

Each of five states × four flags × two profiles was independently restored
and checked. Every repair/check/repeat preserved every physical row and the
complete persistent catalogue.

| State | repair | native check | repeat repair |
|---|---:|---:|---:|
| Settled applied configuration | 0 | 0 | 0 |
| Missing active descriptor | 0 | -1 | 0 |
| Missing staged descriptor | 0 | 0 | 0 |
| Malformed compressed deleted record | -1 | -1 | -1 |
| Malformed ordinary/dynamic history pair | -1 | -1 | -1 |

Repair is not a replacement for configuration integrity checking: native
success on a settled missing-descriptor state does not restore that data.

## Native continuation and later unresolved phases

Restoring each exact Status 200 capture, repairing it, then running native
`config apply --dynamic=disable --force` succeeds, native check/export/repeat
succeeds and the repeated complete physical image and catalogue are identical.
Exports contain 2,627 / 4,411 files. A read-only observer connected to master
recorded actual statuses 100→200→500→100. Additional genuine captures
observed 400 immediately preceding 500 (about 8 ms between reads), and
terminated the owned native process on the observed 500. The *persisted*
500 has 341 / 358 pending NG relations, `.new` clones plus `commit`, retained
ConfigSave, 16 Params `.sinew` records, prospective Files and changed core
seed rows. It is **not** the Status 200 rollback state. A second replay
restored each genuine persisted Status 500 capture independently for all
four repair modes (eight additional controls). Default, `--commit`,
`--rollback` and `--fix-metadata` all refuse with unfinished save operation
(exit -1), as do native check and the repeated same repair invocation. The
complete retained physical service rows and the normalized catalogue are
unchanged after each invocation; all 341 / 358 NG relations remain. Each
disposable database was removed and the removal verified. The observed
Status 500 class therefore requires refusal, not an inferred transition to
Status 100. This does not classify other late states, including the observed
but not independently persisted Status 400, or different save markers.

## Retained immutable receipt hashes

The following identifiers refer to the laboratory manifests, which include
all raw preimage/postimage and completed checksum backup hashes. No private
paths or data are part of this evidence document.

| Receipt | 8.3.27.2214 | 8.5.1.1529 |
|---|---|---|
| Genuine interruption captures | `97e36b97898bf2106b192c7f265675ae87edd83bcb16bd2c5d8a43a4702942ea` | `2836ac30ec4a6a4ca8da8a492654ef4524a527407b67a3e589394916f1eb5e44` |
| Prepared/structure replay (completed eight-case prefix) | `1b9515a523e665e1b3689f1e840cd32a1bf9b653a24b9aa57c0ebafe17304c22` | `c314307e783894739125d89b1e6714c61c31c546aac2d5527f4025b932f35d54` |
| Completed Status 200 replay | `00c0aca9fb4ed1360c2b8bbd2e9cc982395da7d7316186a1c98d63aa7126b653` | `6f380c79cc1c6b7748287ba6c1f749aa374194b9c720944b5e3add1ae7306f7e` |
| Completed compact controls | `e0e6390e45052a1dc70a9f3e087b9ad5f87c04a9f106696f14294c388a4036b3` | `c9eeaebcc3249478c4861bfbfce839cab1967c9c3cd5f44512b64569c85da62f` |
| Native continuation | `ecd0667e390b344ed2db5940d2ba0d91d0cb702d9eec1c52523f30c17ad77e1d` | `7d431355e4587f39b702cf91f7faaaa708f8fc5070706c706a5e0e5aad54de00` |
| Genuine persisted Status 500 captures | `0b843a87a980a8da7c0e2e4b8c7a69713363b980eb562fcbbb56eaa1297c17a1` | `c1a2101e92d4a0901065ab7a2113b30e5bfddb317ceb94136bc31a77f15965df` |
| Completed Status 500 mode replay | `c69a867b5a9a6225a32a315e953595a7a7ab19f24945efef8987b201763fd55c` | `b82ec0ac2d6247ad019ae973fda280a3c5aeae62c1e3cc2345711b2f1bb7283f` |

The first prepared/structure harness completed its eight controls per
profile before a comparison-harness bug encountered dropped relations in
the ninth case; the independent completed data matrix contains all four
corrected Status 200 replays. Candidate live parity must be sealed against
the exact integrated binary separately; these are native oracle receipts,
not candidate acceptance.
