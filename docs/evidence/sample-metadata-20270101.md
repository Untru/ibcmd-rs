# Sample metadata on 8.3.27.2214 (Designer 2.20)

Measured on 2027-01-01 for #1646. The combined configuration covers 6,486
of the generator's 6,551 variants. The other 65 are independent root cases.
The SHA-256 of the combined CF is
`a78b813e2b64504ea5f46696b4f9b97fc370cc391a4e6cf9497c742b0fc5b7b5`.

## Method

Run `python -I check_sample_metadata.py SAMPLE --verbose` with Python 3.11.
`SAMPLE` contains the original CF, generator source and native Designer dump.
The script reads the Format16 directory, inflates individual descriptor
streams and walks the configuration and child collections. It reconciles
the UUID roster with ConfigDumpInfo, checks the headers against the entry
keys and compares the affected fields with native XML by identity.

Both passes covered 23,888 descriptors in 55 kinds including Configuration
and 11,221 inline records in 17 kinds including hidden fields. The script
checks a snapshot of the writer layouts against the schema and reader
guards for revisions, arities, scalar domains, collection classes, reference
lists, attribute bags, type patterns, typed values and command wrappers.
It checks form descriptors only.

With `--baseline`, the checks for the readers at `9d7b876ab` flagged one
StyleItem, two Catalog attributes and one InformationRegister resource.
Only the first refusal was observed in the export log. The other three
follow from the constant-slot checks in `decode_attribute_item`. The updated
checks reported zero findings. This diagnostic does not execute the Rust
code, resolve every reference, inspect auxiliary bodies or prove parity.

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

The last two fields follow DataHistory in 81 Catalog.Attribute revision 6
wrappers (8 fields) and 610 InformationRegister.Resource revision 8
wrappers (7 fields). For each class the native dump showed the following.

| Stored tail | Catalog attributes | Register resources | Designer properties |
| --- | ---: | ---: | --- |
| `0,{1,nil}` | 79 | 608 | Both omitted |
| `1,{1,nil}` | 1 | 1 | `BinaryDataStorageLocationUse` is `DontUse` |
| `0,{1,uuid}` | 1 | 1 | `BinaryDataStorageLocationUseField` equals the referenced object's full metadata name |

Here `nil` denotes the all-zero UUID. The two nonzero UUIDs resolve to a
Catalog and an InformationRegister respectively. The register resource
already supported the use flag. Other attribute wrappers retain their
existing constant-slot checks.

## Declaration-only templates and external sources

- Both ActiveDocument templates have code 2. CommonTemplate stores
  `{4,header,2}` and the owned Template stores `{2,2,header}`. Neither
  UUID has a suffixed entry in the CF. Neither source nor native XML has
  a companion tree. Import stages only the 2.20 declaration in this case.
  A companion still requires a body codec.
- The six owned forms each under Table, Cube and DimensionTable use the
  bare envelope `{1,{13,header,type,help,purposes},0}`.
- The default form UUID and native property agreed for eight Table slots
  (choice, list, record, object), four Cube slots (list, record) and six
  DimensionTable slots (choice, list, object). Each property occurred
  twice and all 18 targets were CommonForm. Other object kinds remain
  invalid as form targets.

## Remaining import boundaries

The import log also records 12 external-source Function type refusals
(four compound types, six configuration types and two qualified primitive
types). The closed XML admission rules are unchanged. For the
ChartOfCalculationTypes AdditionalIndexes case the inflated suffix 4
entry was 291 bytes and the native XML was 634 bytes. These lengths do
not establish a reversible body mapping. Form bodies were excluded.
