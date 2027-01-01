# Sample metadata on 8.3.27.2214 (Designer 2.20)

Measured on 2027-01-01 for #1646. The combined configuration covers 6,486
of the generator's 6,551 variants. The other 65 are independent root cases.
The original CF had SHA-256
`a78b813e2b64504ea5f46696b4f9b97fc370cc391a4e6cf9497c742b0fc5b7b5`.
The second CF used to recheck the wrappers had SHA-256
`0883f4542541af45241b4c7eb787aef760e8002cc327e8128be2b816c2915d03`.
Its source and native dump both report Designer 2.20 and Version8_3_27.

## How to repeat

1. Use a combined CF with its generator XML and the native Designer dump
   of the same database. For a fresh measurement generate the 8.3.27.2214
   model matrix with all kinds, defaults, bodies and all values. Import it
   in a disposable database, then save the CF and export the native tree.
   Generated identities can differ between runs.
2. List the entries with `ibcmd-rs cf inspect INPUT.cf`. Match descriptor
   entry keys to the IDs in native `ConfigDumpInfo.xml`. Extract a row with
   `ibcmd-rs cf extract INPUT.cf UUID OUTPUT_DIR` into a fresh directory.
   Read the inflated brace tuple in `unpacked.bin`. Walk the owner's
   counted collections by class, then match each member's header UUID
   to its XML child. Compare the final two wrapper slots with the two
   storage properties. Resolve non-nil UUIDs in the dump index. Count
   omitted properties separately from empty ones.
3. To check the implementation, run
   `ibcmd-rs cf export INPUT.cf NEW_DIRECTORY --platform=8.3.27.2214`
   and compare the properties below by identity with the native dump.
   The synthetic controls need no private files. Run
   `cargo test --locked -p ibcmd-format-schema every_attribute_wrapper_revision`
   and `cargo test --locked -p ibcmd-ir --test basic_db_object_slice --test registers --test style_storage`.

The archive walk counted 23,888 descriptors in 55 kinds and 11,221 inline
items in 17 kinds, including hidden fields. Its separate layout table
treated chart tails as constants. At `30bb3d575` Rust instead shared the
catalog slots with the chart, whose schema lacked their field declarations.
The walk could therefore report zero findings even when Rust would stop
on every such chart. The schema test resolves each consumer across all
profiles and wrapper revisions. Neither the Rust tests nor a successful
product export are claimed by this measurement.

## StyleItem

All 196 rows were paired with native XML. The declared types were 181
Color, 10 Border and 5 Font. One declared Border and one declared Font had
black Color values. The stored value class and XML `xsi:type` agreed in
both cases.

| Stored value | Count | Designer spelling or property |
| --- | ---: | --- |
| Color `{3,4,{0}}` | 1 | `<Value xsi:type="v8ui:Color">auto</Value>` |
| Color space 0 | 6 | BGR integers 0 and 16777215, `#000000` and `#FFFFFF` |
| Color space 1 | 30 | `win:` names for codes -2 through 24 and 26 through 28 |
| Color space 2 | 146 | `web:` names for codes 1 through 146 |
| Border revision 3 | 9 | Styles 0 through 7 and 200, including `Double` at 200 |
| Font revision 7 | 4 | Kind 0 absolute, 1 `sys:DefaultGUIFont`, 2 `style:TextFont`, 3 `AutoFont` |

The only new color mapping is revision 3, space 4, singleton code 0
in both directions. The sample has no space 3 or other space 4 payload.
The existing -1 encoding remains readable and can be written back from
its stored tuple. Revision 4 and palette behavior have no new evidence here.

## Storage settings

In the second CF, 1,491 members across 13 classes ended in a mode and
a wrapped UUID. All were matched to native XML. Here `nil` is the zero UUID.

| Member | Revision / arity | `0,{1,nil}` | `1,{1,nil}` | `0,{1,uuid}` |
| --- | --- | ---: | ---: | ---: |
| Catalog.Attribute | 6 / 8 | 79 | 1 | 1 |
| ChartOfCharacteristicTypes.Attribute | 3 / 8 | 77 | 0 | 0 |
| InformationRegister.Resource | 8 / 7 | 608 | 1 | 1 |
| InformationRegister.Attribute | 5 / 7 | 74 | 0 | 0 |

Native XML omits both properties for the zero/nil tail. Mode 1 emits
`BinaryDataStorageLocationUse` as `DontUse`. Each non-nil UUID emits
`BinaryDataStorageLocationUseField` as the full name of a Catalog or
InformationRegister respectively. For both classes, source `Use` with
an empty reference became zero/nil and both tags disappeared. The native
spelling is the round-trip control. When writing EDT directly from a
stored row, the shared storage-mode binding omits mode 0 and writes
`binaryDataStorageLocationUse` for `DontUse`.

The other 649 tails were all zero/nil with neither property in native XML.
These were Document (76), ExchangePlan, BusinessProcess, ChartOfAccounts,
ChartOfCalculationTypes and Task (74 each), CalculationRegister (69),
AccountingRegister and AccumulationRegister (67 each), all attributes.

Only catalog attributes and information-register resources gain a reference.
Chart attributes keep two constants. Information-register attributes retain
their existing mode field and constant nil reference. These four classes
share their respective wrapper layouts across 2.20, 2.21 and 2.22 in
the schema. The newer profiles have synthetic controls only. Short wrappers
lack the tail and must refuse non-default storage settings.
No row combined `DontUse` with a non-nil reference. The reader and writer
refuse this combination until a native example establishes its meaning.

## Declaration-only templates and external sources

- Both ActiveDocument templates have code 2. CommonTemplate stores
  `{4,header,2}` and the owned Template stores `{2,2,header}`. Neither
  UUID has a suffixed entry in the CF. Neither source nor native XML has
  a companion tree.
- A full SQL patch with an active delta leaves an unchanged template
  and its `<uuid>.0` row alone. This also applies to 2.21, with or
  without a stored body, when the comparison skips the template.
- To stage an added or changed ActiveDocument, the declaration must
  be 2.20, with no companion files and no existing target `<uuid>.0`
  row. A leftover row blocks even a new descriptor. A companion still
  requires a body codec. The same restrictions apply when SQL prepares
  every template because the delta is off.
- The six owned forms each under Table, Cube and DimensionTable use the
  bare envelope `{1,{13,header,type,help,purposes},0}`.
- The default form UUID and native property agreed for eight Table slots
  (choice, list, record, object), four Cube slots (list, record) and six
  DimensionTable slots (choice, list, object). Each property occurred
  twice and all 18 targets were CommonForm. Other object kinds remain
  invalid as form targets. The bare envelope and CommonForm in default
  slots are admitted only for 2.20. Inline ChoiceForm keeps its prior rules.

## Remaining import boundaries

Initial publication still refuses a catalog attribute with a non-default
tail. For an information-register resource it refuses a non-empty
`BinaryDataStorageLocationUseField` even if the mode passes the existing
check. The descriptor alone does not establish a physical table layout.

The original import log also records 12 external-source Function type refusals
(four compound types, six configuration types and two qualified primitive
types). The closed XML admission rules are unchanged. For the
ChartOfCalculationTypes AdditionalIndexes case the inflated suffix 4
entry was 291 bytes and the native XML was 634 bytes. These lengths do
not establish a reversible body mapping. Form bodies were excluded.
