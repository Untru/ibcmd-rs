# Deferred catalog indexes at first application

## Prior platform measurements

The following observations and hashes are from the earlier #817 controls in
`e4993b1ea` and `6a32f9414`. The new implementation uses those measurements.
No platform tool is invoked by these tests.

Both complete native Coverage File configurations contain the public
`CovIndexedCatalog/Ext/AdditionalIndexes.xml` source. The native first apply
on both target builds retains its `.1d` source body and appends the following
logical declaration to the owning table's DBSchema:

```text
{"Additional1",0,{2,"Code","Description"},0,0,0,{0},1,1}
```

The table property tail is `1,"NewGen.AdditionalIndexes","Additional1"`.
The File physical catalog has exactly the three standard indexes and primary
key, without an ordinary physical index for the logical new-generation
declaration. Four independently run small native SQL controls also show the
same logical index and tail, the same four physical indexes, and exact repeat
state. Sealed SQL manifests (SHA-256):

| Platform/backend | Receipt SHA-256 |
| --- | --- |
| 8.3.27.2214 MSSQL | `b355af07e502c40fd528c71b0967ff2afa3a95b8d0ecab268531dbc88834567a` |
| 8.3.27.2214 PostgreSQL | `03bc4e6a1385b64684c96d01591ab7f6df892d20cf1896df1e0a359120978ad7` |
| 8.5.1.1529 MSSQL | `fc3561f9933d24cbc3544ee8679bff5ac229b675795fbb29a21f9c015a3fbf8f` |
| 8.5.1.1529 PostgreSQL | `c9cca55ffd885fd52345239154d3634c0a847c865535ea6124966c9d5cea2fde` |

## Multiple indexes and included fields

Native PostgreSQL 8.3.27.2214 (`1587cb16e381d7d7178897f72496df8b51eac49fc8b4966d6785169082f27e7f`)
and MSSQL 8.5.1.1529 (`778828beb398ed9a6f7e28bb47f6795c239ac0a7f61624cf4a7c185da7bf2d91`)
two-index controls retain declaration order independent of source UUID sort.
The second indexed field is the owner's allocated `Fld54`, and included
DeletionMark is stored as `{"Marked"}` in the counted included-field list.
The table has **one** additional-index property, with comma-separated value
`Additional1,Additional2`, not one property per index. Other independently
checked PostgreSQL controls show an included Marked field on both profiles.
All valid cases retain only the standard physical indexes. An invalid native
MSSQL 27 probe lacking both configuration root and application relation was
excluded rather than counted as evidence.

An independent census of 232 frozen applied File+SQL controls traversed
15,490 table/subtable records and 17,772 indexes: 17,761 ordinary indexes had
final flags 0,0; all 11 NewGen deferred indexes had flags 1,1 and a linked
property; none used a mixed flag pair. The schema view enforces the complete
reverse linkage, ordinal identities, counted indexed/included names and field
membership, unique names and disjoint key/include sets before excluding
anything from immediate physical lowering. Native index IDs are compared as
UUIDs rather than case-sensitive text.

## Current regression checks

The pinned Coverage samples use Code and Description on CovIndexedCatalog.
On the unmodified planner, the corresponding catalog body fails at asset
admission. The bootstrap tests exercise the framed body on both profiles.
They check the full logical schema, retained source and unchanged immediate
index plan, with separate two-index, inclusion, alias and malformed controls.

Run `cargo test --locked -p ibcmd-restructure-engine --test bootstrap additional_indexes::`.

## Provenance of the six archived SQL controls

These historical controls measured platform output only. Each manifest
marks candidate acceptance false. The ibcmd-rs executable initialized an
empty database at commit `1409e0fc9e424f7ed64cadf302daf0e639c664e3`,
SHA-256 `bb8d745aa0f50c84b00a0d1ad4f74aa174caddf62ad1aae2a67d169947ceed08`.
The four source files per control were derived from fixture commit
`b9147cbc08fde8d7816f4dcdd7a2511f0d5a8549`. The archived command sequence
was ibcmd-rs `infobase create --create-database` with the listed platform
and backend, platform `infobase config import`, then two applications
with `infobase config apply --dynamic=disable --force`. No platform command
was rerun for this review. The original applied row and catalog snapshots
were checked against the six sealed receipts above. The hashes in the
repeat snapshot match both applied hashes in each receipt.

All three hashes below use SHA-256. The source digest covers the compact
UTF-8 JSON path-to-hash map in ascending key order without ASCII escaping.
The last two columns cover the archived snapshot bytes.

| Manifest prefix | Control | Source tree | Applied rows | Applied catalog |
| --- | --- | --- | --- | --- |
| 03bc4e6a1385 | 8.3.27.2214 PostgreSQL simple | `1d7d99db8ca4cf60001a59f839ca16106177b7048caa7f8645df097733a4ced8` | `fbb064a1546c42951950f263659e6a1bd01a7ce3c854af7d74587ec27198ba9b` | `ed3d5319b0bf676197fc00440d59839d9920a063123276d0a1b9b47581fcd30d` |
| 1587cb16e381 | 8.3.27.2214 PostgreSQL two | `2723fd5ec07f38ac3554290c14ccd8fed6462b74d218f3e902aa063a60783b2d` | `a12de5a59e3f641bb6b7df4670cb9bb0a1541f1f288e31dbea1fd11fbe61ac04` | `41641ad0c9d188d6afd53de40980be6c8572df38f3ae2796273f6492b233cccc` |
| 778828beb398 | 8.5.1.1529 MSSQLServer two | `2a7579b886207395b389bb0bef9c92e0ab51cb285e2385991ae95195b273adbb` | `cb9655c5ac7590ef1d236513331c2ca9d5b12e29706c6b2f27c1e23f3efefa1b` | `ec8993dc520ce963c18fc531ccdcf8cca0461da61aede6e36f699b0a846adabb` |
| b355af07e502 | 8.3.27.2214 MSSQLServer simple | `1d7d99db8ca4cf60001a59f839ca16106177b7048caa7f8645df097733a4ced8` | `6b1bc019306dd8e6ab376ef7935aea0b2ba60fdcdc62b2a6b28d8491dcc10805` | `8a5de0b441d77c4fe425d57c62b800ff7f8567c7690b406de2cdbf6cbd10d845` |
| c9cca55ffd88 | 8.5.1.1529 PostgreSQL simple | `9deeed6e29aab678a2d59862eb6f93ef9efe6c071a762b74557f066161e3bb35` | `58c9a78f644f0df39d14a8712715c31517684ae53c8d0ccdad4ae7f96cd3151f` | `53f6e91a0c5fc44fdbc579af8a68271eca0e324d74ad6b33e40a480168bc4826` |
| fc3561f9933d | 8.5.1.1529 MSSQLServer simple | `9deeed6e29aab678a2d59862eb6f93ef9efe6c071a762b74557f066161e3bb35` | `bd7dadb38b84196fa9c11a8a04c8ea0c66eb04fa57c2baa17b51f79e0a455f1b` | `e3a2a9bef6eccfbd0ba043e7765ea3efb72ba49abb7aaa1187ec3a468952916d` |

The additional Ref control is a local planner regression. The compiler
emits the catalog Ref key and the table builder defines ID. The regression
checks ID in the logical index on both profiles, keeps the immediate table
plan unchanged, and refuses Parent, Owner and IsFolder when absent from
the physical layout. This control does not extend the historical SQL sample.
