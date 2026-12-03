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
