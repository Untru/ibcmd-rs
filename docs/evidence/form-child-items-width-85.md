# ChildItemsWidth on 8.5 (#1620)

The 8.5.1 export at `37edbccd5` refused 7 forms in one configuration and 9
in another. Each refusal left both Form.xml and Module.bsl unwritten.
All 16 failures named `Form.ChildItemsWidth` and either `LeftWide` or
`LeftNarrow`.

Native exports of the same configurations on 8.5.1.1621 and 8.5.4.2145
preserved the 8.3.27 spelling in XML 2.21 and 2.22. The comparison covered
43 form roots and hundreds of inner groups. All five explicit values survived
without omission or substitution. These counts describe the original comparison.
The repaired exporter has yet to be measured on those inputs.

## Storage

The isolated 8.3.27.2214 measurements place the property at Form [12],
Page [20,3] and UsualGroup [20,2] in unshifted records. The 8.5.1.1621
delta inherits all three mappings, as does the 8.5.4.2145 delta over 8.5.1.
Every code below is measured for all three owners.

| Code | Exported XML value |
| --- | --- |
| 0 | omitted (Auto) |
| 1 | Equal |
| 2 | LeftWide |
| 3 | LeftWidest |
| 4 | LeftNarrow |
| 5 | LeftNarrowest |

## Why only some forms failed

The exporter upgrades older bodies through FormIr. Only the root declared
this field. Its shared profile map omitted LeftWide and LeftNarrow
and assigned 2 and 3 to LeftWidest and LeftNarrowest. The upgrade checks
the XML word, so those two longer spellings still passed. The native body
reader and writers already used the measured codes independently.

Page and UsualGroup previously passed the XML through without checking
the property. Bodies already stored in the 8.5 layout follow a separate
route that applies stored facts without the legacy upgrade. Neither route
encountered the incomplete root check. The comparison does not identify
the storage route of each successful form.

## Other enums

The audit compared the 21 enum maps bound to managed-form fields and
the 8.5 scalar fact rules with native form probes and resolved slot tables
by owner and XML tag. It looked for non-default words exported unchanged
in 8.3.27 and either 8.5 target. Omitted defaults, normalized aliases and
8.5-only words do not establish a shared spelling.

No other upgrade field lacked a measured shared word. One Button fact map
treated code 1 of `OnMainServerUnavalableBehavior` as omitted. All three
slot tables give MakeDisable at [51], with Auto at 0 and DontChangeBehavior
at 2. A writer exception already recovered MakeDisable from the slot table.
The corrected map makes that exception redundant.
