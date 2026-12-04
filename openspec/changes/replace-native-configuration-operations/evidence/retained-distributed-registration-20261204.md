# Retained distributed registration rows

This checkpoint introduces a shared row decision for an otherwise admitted
retained registry, owned Form or owned Template publication. It is not a
general distributed ExchangePlan schema migration. The complete retained
ExchangePlan graph, DBNames/NamesTables, relation definitions, current-node
markers, remote-node identities, registration IDs and historic file-list
keys must be bound. No empty-state inference is made for a populated
register. The previously admitted current-node-only proof remains separate.

The failing-first generated row test refused before the implementation. It
now verifies missing remote pair insertion, existing current and remote
message resets, preservation of historical file-list order including gaps,
new descriptor registration, unrelated rows, idempotent replan, and strict
orphan/duplicate/missing-node/marked-node/current-marker refusals.

For both exact profiles the same actual compiled CommonForm stage is tested
with two remote nodes, a selected registration and a missing remote pair.
The portable plan and the SQL Server registry projection derive the same
row output. Recovery row artifacts rebind the exact Node allocation and
cannot accept a changed own marker. SQL rendering is tied to the retained
stage/removal guard rather than the legacy registration writer.

The actual disposable File test seeds two real Node rows, applies the
generated add and remove stages, observes both registration rows and their
file-list keys, resets a selected message, preserves the complete Node and
other physical tables, and repeats without any file byte changes. Both
8.3.27.2214 and 8.5.1.1529 pass. The original actual current-node-only test
also passes unchanged. The required nullable-key codec has independent
[runtime evidence](retained-distributed-registration-nullable-key-20261204.md).

PostgreSQL and MSSQL executors carry the same exact registration preimage
and postimage; PostgreSQL has a separately versioned inverse artifact and
replans the registration rows against the live source-bound configuration
postimage. SQL Server journals the complete typed row sets and requires a
coordinated rollback backup for committed registration mutation. No live
SQL success is claimed until the separate matrix runs on the integrated
candidate.

The own-only compact SQL runner (`tools/own-distributed-registration-sql.py`)
has passed a real source-only run on both profiles using sealed candidate
`6a180047465f4ef2cfa6854b5aa75520618dbb99` and fixture pin `0b42ad11`;
aggregate receipt SHA-256
`d16a5adb28462c40370b3895a15cd31575547844a53499a701b1cf94dfb65f32`.
That run created no SQL databases. The actual SQL matrix includes seeded
remote nodes, add/remove, selected and missing registration, marked-node
refusal, rollback/recovery, reapplication, exact XML and repeat.

## Live SQL acceptance, sealed integrated candidate

Actual own-only matrix run `own-distributed-registration-cd64a65cbe`,
candidate `baf5456f424b794d3b8efadbfc28864b6447a1a2`, SHA256
`76c46c8c8c02a56c3a4a8972bedc8b3a8016c9c1a99982f01d78a1252eec0b62`,
fixture pin `0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`, aggregate manifest
`dc73877a92cc57eab4a521853dba5fbc75fca68da50a3a02cabb70e6c4d8e7ef`.
All four owned targets were dropped and their absence verified. The two
MSSQL databases started from a 3,809,280-byte generated File seed each.

| Backend / profile | Result | Individual manifest SHA256 |
| --- | --- | --- |
| MSSQL 8.3.27.2214 | Add and inverse remove, marked-node refusal, rehearsal, rollback backup/restore/reapply, own export/repeat exact | `c9c28abb4be00c20fc6e05088053476c5ed669751cb14bc0c6f638e8fe7f0475` |
| MSSQL 8.5.1.1529 | Same complete cycle | `9e719dd75b6bd2049ba49b45b1658e8cab469910a7fa8f11348faa2ba947a74d` |
| PostgreSQL 8.3.27.2214 | Initial apply safely refused lock contention `55P03` on the persistent catalog; exact preimage unchanged | `cbdff1bea0e0da5448d92f81877a8351a305b19ea5ec331429923fc015589ca0` |
| PostgreSQL 8.5.1.1529 | Initial import/apply and actual remote-node registration seed succeeded; retained add refused a filename wire-type mismatch, exact staged preimage retained | `8b61065c845d06e0d75a30f2ee06304145a2205aab192ba53af8a70405a1e8f5` |

Each successful SQL Server transition produced exactly three registration
rows and their three filename rows; only the two proved registration
relations changed among all nonservice relations, and the physical catalog
was exact. The SQL Server marked-node control was refused before writing,
then the original eligible stage was applied. The actual restore and
reapply compared the full physical registration preimage and postimage, and
the final unstaged repeat was exact. No native process was used.

The actual PostgreSQL 1529 failure revealed that the driver treats its
character-column OID as `Other` rather than `Text`. The registration row
reader now explicitly requests that bound filename column as protocol
`text`, without altering the physical definition, content, SQL mutation or
lock. Targeted SQL generation regression 1/1, all four shared/actual File
distributed-leaf tests, and scoped Clippy passed. The corrected live PG
matrix is still required; the 27 lock refusal does not justify relaxing
the persistent-catalog lock.

## Both-profile PostgreSQL execution (2026-12-04)

The clean `cb4a2840682b11cd8f162beb7fe5c810ecc8d9ab` binary
(SHA256 `091569bd92bc7f432c312fc29ec2d89e222165f0e4897fc4bd2a4d381a4a0e38`)
passed initial creation/apply, populated remote Node and historical
registration seed, and exact retained source import on both profiles.
Both actual retained add operations then refused with PostgreSQL 42804:
`column "_filename" is of type mvarchar but expression is of type text`.
The complete stage remained unchanged. All two databases were dropped
and verified absent; 20,763,553 bytes of scratch were removed.
Manifest `own-distributed-registration-6ed06263c1/manifest.json`,
SHA256 `4dc27ec813459e8971424c59cf25c1e4628b5186f6af6fadd946ec245b096cf4`.

The PostgreSQL mutation now obtains the exact, already verified filename
column type from the shared physical renderer, retaining a text protocol
parameter and explicitly converting it to the actual bounded storage
type. The shared transaction, exact-row and before/after census checks
are unchanged. The targeted SQL rendering regression passes for both
read and insert; a new sealed actual SQL replay is required.

### Replayed PostgreSQL transport and complete-stage selection

The clean `f03bda2064d53499ab2ba17cdb238f5e15718e88` binary,
SHA256 `89f49cdceaf565c3ad63c98e630e61a434968066130f70107773ee4c3bc4633a`,
passed actual add and recovery on both profiles. On 27 the subsequent
reapply refused a transient `55P03` lock on public.params. On 85,
reapply completed but the exact unrelated-registration comparator failed.
The owned stage included ten logical staged rows, five with byte-identical
complete payloads to the old Config. The unchanged Catalog descriptor's
payload was exact in old Config, ConfigSave and published Config;
nevertheless its historical message 71 was reset to null and an extra
remote Catalog registration was created. Recovery reproduced the exact
original data and stage. This fails functional acceptance even though
the PostgreSQL filename storage cast has proven correct.

Both candidates were dropped and verified absent; 22,190,530 bytes of
scratch were cleaned. Aggregate receipt
`own-distributed-registration-14edbd1d5a/manifest.json`,
SHA256 `b0ae6c92f15b540b1354e84ac7018225eaeb8c4c2fa01cabc93cc85c6a16f50b`.

The registration decision now derives touched names from the complete
physical staged payload (all parts, size/attributes and bytes), not
ConfigSave presence or regenerated stage timestamps. Introduced and
removed rows still pass their exact descriptor/body/registry binding.
The shared decision is used by portable/File/PG and MSSQL projections.
The laboratory runner also verifies the complete preimage for reapply
refusals. A single retry on 55P03 is permitted only for the same unchanged
owned stage after that database has no active sessions, without killing an
unrelated session or changing the candidate lock protocol.
The corrected complete-stage registration lifecycle requires a new
sealed live replay.

Verification of the complete-payload selection correction:
`cargo test --locked -p ibcmd-config-apply --lib portable::registrations::`
passed 3/3, including the full retained unrelated historical row
regression and both existing strict row decision tests.
`cargo xtask check --base f03bda2064d53499ab2ba17cdb238f5e15718e88`
passed all four steps; 421 config-apply unit tests passed and the existing
integration suites passed. Format, Clippy, root compile, unchanged
physical-adapter policy and strict OpenSpec validation all passed.

### Complete corrected SQL replay

Clean sealed `1f2ecdccf19c7e48b60a8850ede14d3a56ebe976`,
SHA256 `d193e612e834211496648657163d9fb3fbd07d9405f60c3ca8c73469da1c6d1f`.
All four MSSQL/PostgreSQL profile combinations passed the entire actual
retained registration cycle: missing remote pair insertion, historical
unrelated registration/message/file and every unrelated table unchanged,
marked-node refusal, inverse removal, exact recovery and deterministic
reapply, own export and no-stage repeat. This also rechecks both prior
successful MSSQL profiles with the shared complete-payload filter.
No native invocation. All four targets dropped, absence verified and
66,191,264 bytes of scratch removed.
Manifest `own-distributed-registration-6d5c967dcd/manifest.json`,
SHA256 `fbd7614a6388a84c803a98aa0c88f5ed012989d8b864fb502947734dc8928ac5`.
The exact measured live SQL leaf transition is now complete; broader
distributed schema migrations and the mixed assigned-user/display
acceptance remain separate scopes.
