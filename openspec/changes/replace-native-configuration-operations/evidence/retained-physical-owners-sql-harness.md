# Own retained physical owners — live SQL harness

The harness `tools/own-retained-physical-owners-sql.py` exercises independent
retained own-field addition and retirement of the five represented physical
reference-owner families. It reuses the bound SQL custody and recovery
helpers from the retained reference fixture runner. It performs no native
configuration source operation.

The selected source consists only of the pinned public Coverage descriptors,
an empty configuration scaffold and one synthetic Catalog reference target.
Each backend/profile has its own disposable database. Its rows and schema
contain two synthetic records per application relation (ten relations
including the reference target, route points, leading/displaced calculation
types and displacement numbers). Each field transition checks the complete
old and new relation census, standard/retained cells, indexes, DBNames,
XDTO, registry, canonical XML and ConfigDumpInfo identities. All five
additions occur independently before the five independent removals; an
optional Task anchor tests preserving a populated extant own field during
another addition and retirement. An actual shape change of the inverse
BusinessProcess point relation is a negative control.

The XDTO attestation removes/inserts only the exact own property wire line
at its measured position in the selected owner; every other XML byte and
property name is preserved. The registry attestation projects the complete
ordered records with class UUID bindings (not mutable numeric kind indices),
validates first-use class ordering, and checks the exact authored synonym
and flags. The stored NamesTables payload is byte-exact. The Config and
Params payload changes are bounded to the staged promotion and the typed
cache/epoch updates; the only admitted Files change is the exact measured
mobile version prepend. ConfigDumpInfo checks the full metadata identity,
parent and version-presence tuples and the stored generation's little-endian
UUID encoding, including unchanged generations of unrelated metadata.
Populating each test field assigns the two distinct existing Catalog
identities by owned row identity and compares all other rows/cells and the
catalog. MSSQL catalog verification covers the fields actually captured by
the existing census helper; it does not claim unobserved physical facts.
The stored-schema proof checks byte equality of `DBSchema.SerializedData`
and the main `SchemaStorage.CurrentSchema`, exact settled status and empty
generation markers. The complete decoded schema permits only the selected
nonnullable `Fld<n>` typed Catalog reference field addition/retirement and
the measured movement of that rebuilt table within the schema list. All
other serialized table declarations and non-main storage rows are exact.

By default exact recovery and reapplication are checked for every
transition. The explicitly smaller `--recovery-scope representative` scope
instead checks calculation-chart addition and Task retirement recovery
while still performing every independent structural transition and repeat.
The receipt records which recovery operations actually ran.

For a populated PostgreSQL restructure the recovery artifact also identifies
a closed database-resident original generation. A subsequent physical apply
is intentionally refused while that generation remains resident. After each
checked recovery, the harness proves that the old bound namespace is absent
and deletes its verified immutable local artifact. After replay (or the
initial application when recovery was not selected), it binds the actual
current artifact and its sealed namespace to the owned database name/OID,
invokes the own `postgres-config-finalize` command, verifies the complete
observed public snapshot is exactly unchanged and the unique retained
namespace is absent, then deletes the unchanged local artifact. This is an
explicit required lifecycle, not an assertion that unchecked successor chains
are supported. MSSQL retains its separate verified backup/restore lifecycle.
Both first and replay publications bind the sole artifact immediately on
success, before snapshot or source verification. An absent/extra/changed
artifact census records a blocked recovery root and any unexpected paths so
the enclosing cleanup cannot delete ambiguous evidence. After the process
guard, the artifact deletion rechecks its original parent/directory identity
and every original content hash; it never replaces that identity with a new
one. A failed check remains a blocked exact cleanup, including for the final
containing-directory pass.

On the sealed build `b958f5af57670f8aa6c01e89a2a8640b858504c5`, the first
PostgreSQL 8.3.27.2214 ChartOfCharacteristicTypes full add/recover/replay
succeeded; the next add of a ChartOfAccounts field was refused by the
resident-generation guard. The staged preimage was exact after refusal
(all table/service deltas empty; physical catalog equal). The old harness
had deleted the replay artifact before explicitly finalizing its resident
generation. Failure receipt `own-retained-physical-sql-d583301c88044bd9b5dd07d0252b6e71/manifest.json`
SHA-256 `3d79b058eccd478d77fadbb400e347c2ba2e61834e9c21081a5a97f5f25b1f93`,
case SHA-256 `10c31374f15bdb6a5970cd2d3161ec4a50f035528befe8b41c8c7698490aeea0`.
The owned 12,228,287-byte database and all temporary artifacts were removed
and independently verified absent. This explains the required finalization
step; no post-fix live PASS is asserted until the owned matrix is measured.

Example (supply the actual clean sealed binary's full Git commit and SHA256):

```text
python -B tools/own-retained-physical-owners-sql.py --binary <bin/ibcmd-rs.exe> --binary-sha256 <sha256> --commit <commit> --fixtures <read-only-pinned-1c-fixtures> --backend all --same-owner --execute --confirm-owned-targets
```

Omit `--execute` for preflight. Only the already-bound F laboratory and SQL
custody helpers may be used. The source pin, binary and command executor
paths are checked before creating anything. The case receipt records the
disposable database and every discarded snapshot, intermediate source,
export and recovery artifact; the existing database cleanup proves absence
before the next case. An exact cleanup failure is not retried through a
broader enclosing directory.

PostgreSQL creates the disposable database explicitly from `template0` in
`pg_default`; the template and owned database must occupy only `pg_default`.
Before creating or modifying a database, the runner binds the cluster,
base/global directories, every registered tablespace location and its
expected mapping under the F lab. Effective default and temporary tablespace
settings cannot redirect writes. The created database OID and actual
`base/<OID>` directory identity are retained and verified before subsequent
operations/cleanup. MSSQL binds the created database ID, creation time and
the original exact SQL directory identity before calls; the final drop and
restore commands recheck both data/log paths, creation identity and absence
of sessions in their own command connection. A changed or unresolved identity
blocks mutation or deletion, rather than trusting the reusable name alone.

Static checks (2026-12-05): Python AST parse, exact pinned source
generation and reversible independent edits on 8.3.27.2214 and 8.5.1.1529,
`python -B tools/test-own-retained-physical-owners-sql.py` (34 passed,
including negative mutations of XDTO, registry, ConfigDumpInfo, unrelated
service payloads, field mapping, PostgreSQL column definition and
permission-error absence, serialized schema/idle state, SQL database identity
and lab path custody, bound PostgreSQL artifact/name/OID/namespace differences,
and refusal paths that cannot reach artifact cleanup, including ambiguous
artifact counts, changed post-guard identities/hashes and replay binding
before a subsequent failed snapshot).
Live PASS requires the sealed run's actual per-backend/profile receipts
and cleanup verification, recorded separately below.

## First full populated SQL structural cycle (2026-12-05)

The clean sealed `b958f5af57670f8aa6c01e89a2a8640b858504c5`, executable
SHA-256 `f954758062e016bdab7eaca3d09ec60f0450a5b68a42f0761041d1b3b9196943`,
completed **12/12** independent transitions on SQL Server 8.3.27.2214 with
`--same-owner --recovery-scope all`. The 6 additions and 6 populated
retirements cover ChartOfCharacteristicTypes, ChartOfAccounts,
ChartOfCalculationTypes, BusinessProcess and Task (two Task fields).
Every transition verified exact active/staged/service/catalog/app data,
XML/ConfigDumpInfo, repeat, backup/restore of the staged state and replay.
The companion-table extraneous-index control refused unchanged; restoring
that exact catalog allowed subsequent execution. Fixture XDTO UUID/cache
order and characteristic-attribute XML order were independently corrected
against the typed model before this run; no product rule changed.

Immutable completed result (success=true, native invocations zero):
`own-retained-physical-sql-5c4387b3ef2f4379bfa7cbd40fb3904c/manifest.json`,
SHA-256 `6218f238e53c8a96b553766c2a7ccce12745fcb68f964d4a0b8a03ef9bfd60d8`;
case receipt SHA-256
`f63dec2c0b551e94ccad9f7bf11b1046b481a903ae125694b6094758938d7c06`.
The measured run took 564.9 seconds, including 923 subprocess steps. The
64 MiB disposable database was dropped and exact absence verified. Its
235 intermediate cleanup actions removed 76,515,344 bytes plus
21,679,264 bytes of discarded snapshots and 11,398 bytes of final scratch;
largest recovery artifact 259,648 bytes and backup 1,679,360 bytes. Only
compact checked evidence remains.

On PostgreSQL 8.3.27.2214, the first CCT addition including recovery and
replay also passed. The second publication was refused, with the entire
staged preimage unchanged, because the prior replay recovery generation
still binds the public identities. That is an expected safety guard:
the retained generation must be recovered or finalized explicitly before
the next structural publication. The initial runner discarded its local
artifact too early without finalizing that generation. This result does
not claim PostgreSQL matrix completion or automatic successor chains.
Failure receipt `own-retained-physical-sql-d583301c88044bd9b5dd07d0252b6e71/manifest.json`,
SHA-256 `3d79b058eccd478d77fadbb400e347c2ba2e61834e9c21081a5a97f5f25b1f93`,
case receipt `10c31374f15bdb6a5970cd2d3161ec4a50f035528befe8b41c8c7698490aeea0`.
The 12,228,287-byte owned PostgreSQL base was dropped, absence checked,
and all scratch removed. The next runner revision must retain the current
replay artifact until the own `postgres-config-finalize` operation and
exact public readback prove the bound recovery namespace is absent.

### Additional sealed MSSQL results

The same seal and original runner `a27f21b0230d3783771f64424da3f182b95f69689e6ce8af9919c5b33b27c48d`
completed all twelve structural transitions on MSSQL 8.5.1.1529 as well.
The full recovery and repeated publication checks passed, including the
unchanged companion-index refusal. Manifest
`own-retained-physical-sql-de6463484b984c2b8f611598634f5d37/manifest.json`
SHA-256 `063f91ca3e308378be5f4502ca47dac293158bdab289ccd5c1be5c8f367a2d63`,
case `220829bcc2008ad74afcfb8e34a21b08c8d0d7c2bfeacdd38c0189df2839857c`.
The 64 MiB DB was dropped and verified absent, 235 exact cycle cleanups
removed 77,304,838 bytes, plus 21,679,884 bytes of discarded snapshots
and 11,398 bytes final scratch. Only 611,740 bytes of case evidence
remain, no directories. Therefore the named structural MSSQL cohort is
24/24 across both profiles, not a general claim for all metadata families.

The independent `--register-only --recovery-scope all` scenario on
MSSQL 8.3.27.2214 added, populated, and retired the InformationRegister
own Attribute while retaining dimensions/resources/key and pre-existing
rows, including an exact key-drift refusal, recovery and replay. Manifest
`own-retained-physical-sql-400d492bb6ec40c4875264f7160af375/manifest.json`
SHA-256 `ac84cce093d11b59dbd90c6ca62a207d68bcac40b2f39c8e4ea19ed34f07e33b`,
case `603e4db991f5542b75ee24b740d7b361c0843f09d60e134aae2b8f7312e05c7b`.
The 64 MiB database was dropped and independently verified absent;
53 cycle cleanups removed 14,010,372 bytes, plus 3,937,106 bytes of
discarded snapshots and 11,397 bytes final scratch. 131,463 bytes case
evidence only, no remaining directories. No native tool invocation.

The same exact register-only test then passed on MSSQL 8.5.1.1529 as well,
with 219 actions and both directed transitions including recovery and the
key-drift refusal. Manifest
`own-retained-physical-sql-e61e80646f3f4bceb14ceed330a95d2c/manifest.json`,
SHA-256 `c035f7f74b7627cdbf833314c10cacdb6e9346579de53beb49612401cdc5d5b0`,
case `2068f1f4bc330bb3afc880527ba306317e92ae7d7351faff99f54f505b637e98`.
64 MiB owned DB dropped and verified absent; 53 cleanups removed 14,550,464
bytes, plus 3,937,106 discarded snapshot bytes and 11,383 final scratch
bytes. 131,441 bytes case logs and zero directories remain. Both SQL Server
runtime profiles now have this measured independent-register evidence;
PostgreSQL and wider historical retirement/reuse remain separate.

### Corrected PostgreSQL 8.3.27 live result

The independently reviewed runner
`c8a77636938d3651769970cf772bc88b3a4f32887e4f0433d171b1f0a7346fe0`
on the unchanged sealed candidate completed all twelve physical-owner
transitions and the unchanged negative companion-index control. All
twelve explicit finalizations confirmed the complete public snapshot
unchanged and the exact retained namespace absent; recovery, replay and
source readback all passed. This crosses the previous second-apply
refusal boundary without relaxing it. It does not claim automatic
successor-chain behavior.

Manifest `own-retained-physical-sql-eda87072b9b44a058dfcae0512b8109b/manifest.json`,
SHA-256 `a9a8069a65e6c5defebd83a811f25c0dcf1e83ec219bf2ed7dd1790715eee3bb`,
case `c6bb7ff7ac2d29e87c25f0d7a58bf4affc8a0b6978701fe351d587eb0cbc87f5`.
593.95 seconds and 1,669 subprocess steps, zero native invocations.
13,022,911-byte owned PG database and exact directory verified absent;
63 cycle cleanups removed 46,371,552 bytes (including 25 recovery
artifacts totaling 44,678,864 bytes), plus 62,702,144 discarded snapshot
bytes; zero final scratch/residue. PostgreSQL 1529 and register-only
cases require their own manifests.

The same unchanged sealed executable and reviewed runner passed the
entire PostgreSQL 8.5.1.1529 case as well: 12/12 transitions, 12 exact
finalizations, companion refusal and full recovery/replay/source. Thus
this specific five-family cohort is now 48/48 across both SQL engines
and both profiles; no additional family or automatic successor chain
is inferred. Manifest
`own-retained-physical-sql-66fc7d6bd042419a878be7260f709458/manifest.json`,
SHA-256 `e958153295502150938d00c5705015a4fb1be4b92d15ef39e52eee91ddde160e`,
case `c91dcdca2be926318d287b8bb3531408b287c57ea12a21920d781b2975cfc2e1`.
628.28 seconds, 1,669 subprocess steps; zero native invocations. The
13,104,831-byte owned PG base and directory were verified absent;
63 cycle cleanups removed 46,415,849 bytes (25 recovery artifacts
44,679,765 bytes), plus 62,704,758 discarded snapshots, final scratch
zero and no retained disposable directory. PostgreSQL register-only
and wider historical transitions remain independent acceptance.

Both live PostgreSQL register-only cases also completed on the same
reviewed runner and seal (each add/retire with populated data, identical
retained dimension/resource/anchor/key, extra-index refusal, recovery,
replay and two exact finalizations). Four SQL register cases are now
green across both engines and profiles. PostgreSQL receipts:

| Profile | Directory / manifest.json | Manifest SHA-256 | Case SHA-256 |
| --- | --- | --- | --- |
| 8.3.27.2214 | `own-retained-physical-sql-5576ef6af9e449099171106f52942e60` | `b52ea25826996161ea0414ce3d2210e304941e683ad38cad2bf291b01565d91b` | `37ad8404ebcec560cd7d4c0d74edf23de85c1504ec577b255a53aee2e86e1b28` |
| 8.5.1.1529 | `own-retained-physical-sql-77426c71b0a64b198feaddfc4a761c12` | `b93c40cd599fb297b674e5da31e6d52d9a9eb0e722d9140fdf79c7182c5def6b` | `e8a5ce252069b7605b9007bd7ded91d3c760236afbbc395e6f58f0fc2c5a0b77` |

Each ran 361 subprocess steps with zero native invocations. Owned 11,114,175
and 11,212,479-byte databases were dropped and verified absent, respectively;
6,904,133 and 6,911,840 bytes cycle artifacts plus 11,834,893 and
11,835,873 bytes discarded snapshots removed; final scratch zero. The
historical 1529 post-retirement allocation and mixed register families
still require distinct evidence; no widening inferred.
