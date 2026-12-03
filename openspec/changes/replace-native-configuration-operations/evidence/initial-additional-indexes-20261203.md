# Initial catalog additional-index schema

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

The planner validates the complete source body with schema-owned row suffix
and field identities, checks table ownership and key allocation against the
actual generated table, appends the measured logical index and tail, and
keeps immediate physical creation unchanged. The table view verifies the
new-generation tail's unique declaration and flags before excluding deferred
indexes from ordinary physical lowering. No existing baseline occurrence is
altered; the new production module receives exactly one empty physical-policy
inventory record (zero literal findings).

RED: targeted bootstrap test refuses the unmapped `.1d` asset. GREEN: both
profiles accept the staged framed body, preserve it exactly, match the logical
DBSchema and unchanged immediate table/index plan and service rows, refuse
wrong owner, invalid field code, and count mismatch. 173 bootstrap, 59
restructure library tests and both-clippy checks passed. The native included
field and further table/owner families need separate evidence and lowering;
later steps must prove real backend execution, not only this planner.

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

RED: two native-order additional declarations with an included field failed
initial admission. GREEN: the same test preserves the exact source row,
ordinals, single tail, included fields, native immediate index plan, and
rejects forged ordinary-index names, absent/duplicate fields, unlinked flags,
and same UUID with alternate case. All 182 bootstrap tests and 59 restructure
library tests pass; the physical-policy inventory did not grow in this followup.
