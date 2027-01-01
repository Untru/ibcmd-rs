# Managed form slots on 1C:Enterprise 8.3.27.2214 (#1646)

[The slot table](../../crates/ibcmd-schema/data/form-oracle-slots-8.3.27.2214.json)
maps 1,446 element/property pairs across 37 XML element types, including the
form root, to positions in native storage. The measurement used Designer XML
2.20 and native `ibcmd` 8.3.27.2214.

## Measurement

The generator used the platform's XDTO definitions to construct synthetic
forms. Each property probe varied one property on one form. A control form
provided the baseline for the same element and owner kind. Native `ibcmd`
imported the XML, saved a `.cf` and exported XML. Comparing the input and
export showed which values survived, disappeared or changed spelling.

The measurement matched the form UUID to its `.0` stream in the format-16
container, inflated the stream and parsed the brace tree. The root layout is
member 1 of the envelope. For child elements, the name had to identify a
single record at the same position in both forms. The comparison accounted
for the generated owner's type ID and checked changes outside that record,
including companion attributes and commands. It matched counted properties
by key so inserting a pair would leave the following members aligned.

## Counts and exclusions

The **6,551 variants** in the sample inventory cover a selected part of the
model. The inventory counts a type/property pair and each explicit Boolean
or enumeration value separately. It excludes, among other things, service
types, extension-only properties, external bodies and form properties
without a simple value representation.

| Inventory | Property pairs | Explicit values | Total |
|---|---:|---:|---:|
| Metadata | 1,176 | 1,079 | 2,255 |
| Forms | 1,499 | 2,797 | 4,296 |
| Forms after matching the rest of the XML | 1,446 | 2,796 | 4,242 |
| Rows used by the importer | 1,445 | 2,796 | 4,241 |

The storage comparison read 4,425 generated bodies. These comprised 37
controls, 4,242 property probes, 120 control replicas and 26 other structural
cases. A property summary can reuse an explicit value probe, so the 4,296
form rows refer to 3,423 distinct probes. Of all 4,242 property probes,
4,189 matched the rest of the control XML. The other 53 affected 54 rows.

The importer also excluded the summary for `InputField.MultipleValuesPicture`.
Neither picture changed the stored control. Grouping the remaining rows by
element and property yields 1,446 distinct pairs because explicit values can
establish a property even when its summary was excluded.

## Reading and regenerating the table

`slot_access` contains zero-based paths relative to an unshifted record.
For example, `Table.RestoreCurrentRow` uses path `[54]` for the pair count
and `bag_key` 9 for the value. The reader or writer must first recognize
the layout and account for optional prefixes, counted pairs and columns.
`wire_mappings` lists codes in path order. An inactive container supplies
no code for its children. `replacement` records a spelling change or a
missing value on native export.

The [importer](../../tools/import_form_slots.py) reduces the measurement
CSV to JSON. With the original input, run
`python3 tools/import_form_slots.py slotmap.csv` from the repository root.
The input files are outside the repository. The JSON records the CSV digest
in `source.inputSha256`.

| Measurement input | SHA-256 |
|---|---|
| Synthetic sample CF | `a78b813e2b64504ea5f46696b4f9b97fc370cc391a4e6cf9497c742b0fc5b7b5` |
| `variants.csv` | `93dcd343d5b35862a939d0f1f458bf028bfe52a36075a6ebd00a80e31a2bd11f` |
| `slotmap.csv` | `da4875da2ea01e34d784892b23549d9a7389f39c3e3d4fcc49a6661869eb3f0f` |

## PeriodField.MinWidth

The 8.3.27.2214 sample contains widths 1 and 2. In a separate comparison,
native 8.3.27.2214 imported, applied, saved and exported 17 and 300 unchanged.
Only cell `[39][11]` changed in the body, from 0 in the control to the
literal input number. Zero omits the XML property. The codec uses the same
`u32` type as the other dimensions. The probes establish the encoding,
not the platform's upper bound.

The 8.5.1.1621 (XML 2.21) and 8.5.4.2145 (XML 2.22) sweeps covered 1 and 2.
The same admission rule covers revision 48 records on 8.5. The native
measurements for 17 and 300 cover only 8.3.27.2214.

## Stored field sizes

For a full native field present in overlay XML, omission restores the control
value from the slot table. PeriodField uses zero for Width, Height, MaxWidth,
MinWidth and MaxHeight at option members 1, 2, 10, 11 and 13 respectively.
A field such as TextDocumentField instead restores Width 50 and Height 10.
The writer checks the owner and option revisions before editing these
members. A size without a measured slot and control value is rejected.

Both 8.5 slot tables retain the same paths and control values for all 87
measured sizes across 18 field kinds. The 2.21 writer checks the revision
and length of both the field and its options. It edits the shared members
in place, leaving both 8.5 suffixes intact.

Compact templates have separate, sparse edits. The compact input writer
supports explicit Width, Height, MaxWidth and MaxHeight where present.
The compact text document writer supports explicit Width and Height.
Neither template establishes defaults for missing sizes. XML 2.22 overlays
remain unsupported and report the affected field sizes.

## Limits

A single-property comparison cannot establish interactions between edits,
all legal values of a structured property, or layouts on other builds.
A measured coordinate alone does not authorize a stored edit.

The [Rust matrix](../../crates/ibcmd-form-writer/src/slot_matrix_tests.rs)
derives 3,369 cases from the JSON. It checks 2,790 mapped values, six defaults
without active codes and 573 other property probes. These cases exercise
the codec separately from the native measurement.
