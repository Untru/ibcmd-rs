# Metadata in the 8.5 samples

Measured on 2027-01-01 for #1650 against the reader at `c390af8d9`.
Each combined sample exposes 55 affected descriptor files. Five Enum files
occur in both directions. The table counts them once.

| Cause | Export per build | Bootstrap per build | Stored evidence |
| --- | ---: | ---: | --- |
| External source form wrapper | 0 | 27 | Nine bare records per Table, Cube and DimensionTable |
| External source default CommonForm | 0 | 18 | Eight Table, four Cube and six DimensionTable references |
| EnumValue direct colors | 5 | 5 | Two RGB, one Windows, one web and one built-in style |
| ActiveDocument declaration | 0 | 2 | One CommonTemplate and one owned Template without bodies |
| StyleItem automatic color | 1 | 0 | Revision 4, space 4, code 0, mode 4 |
| PaletteColor automatic color | 1 | 0 | Same tuple |
| StyleItem absolute font | 1 | 0 | Revision 8, mask 831, 20 fields |
| Total | 8 | 52 | |

The two export logs each stop at the first automatic StyleItem. The other
export counts come from comparing stored values with the reader guards.
The bootstrap logs have 135 and 635 refusals. Excluding 83 and 583 form
body failures leaves the 52 metadata rows above in each log. No form
element or body codec changed.

## Inputs and method

| Writer | Designer | CF SHA-256 |
| --- | --- | --- |
| 8.3.27.2214 | 2.20 | `0883f4542541af45241b4c7eb787aef760e8002cc327e8128be2b816c2915d03` |
| 8.5.1.1621 | 2.21 | `e95592fa451117cd0fbe824d6ac7c0eb518932bc7588ed4196f84a67a6348320` |
| 8.5.4.2145 | 2.22 | `328167657c8d0c863c6813d8f41bcf73041398d455190697e326e3a51014bfe1` |

The separate lab diagnostic `check_sample_metadata_85.py` takes the parent
of the two sample directories and an optional `--control` directory for the
2.20 color census. Use Python 3.11 and `--verbose` for the per-kind counts
and variant verdicts. The script derives from the [2.20 audit](sample-metadata-20270101.md).
It reads Format16 pages in memory, inflates the root and UUID descriptors,
walks counted collections and joins each descriptor to native XML through
the dump index. It checks the root roster in both directions. Inline objects
are counted with their parent, including implicit fields.

| Combined sample | Model variants | Metadata variants | Descriptors including root | Kinds | Inline items | Inline kinds |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 2.21 | 7,239 | 2,296 | 25,007 | 56 | 11,272 | 17 |
| 2.22 | 7,653 | 2,710 | 25,030 | 57 | 11,282 | 17 |

The diagnostic uses a snapshot of reader domains for record tags, arities,
flags, enumeration codes, typed values and child classes. It checks XML
spellings and references for the measured differences below. It joins
`model-changes.csv` to native properties by kind and tag, and consults
`variants.csv` for model entries absent from the combined dump. Individual
root and extension variants can live outside the combined CF. A clean
diagnostic cannot establish byte parity or exercise Rust control flow.
Both 8.5 scans completed with zero unclassified findings under these checks.
The diagnostic SHA-256 is
`750144e90fe70648d503b94bbc54baee7f19be275fdf8064312545aa6b7f9ea2`.

## Owners and templates

* All 27 EDS forms per build have the envelope `{1,record,0}`. The record
  has revision 14 and six fields in 2.21, revision 15 and seven in 2.22.
  Each family has seven Any, one Taxi and one Version85. The 2.20 record
  remains revision 13 with five fields. The existing layout selector still
  handles configurations carried into 2.21 with an older storage layout.
* In each build, two CommonForm targets occur for each default property.
  Table uses choice, list, record and object. Cube uses list and record.
  DimensionTable uses choice, list and object. Every non-nil UUID resolved
  to the exact qualified name in XML. A missing or non-form object fails.
* Both ActiveDocument declarations store type 2. CommonTemplate uses
  revision 4 then 5, owned Template uses 2 then 3. Neither source nor
  native tree has a companion directory. Neither CF has a suffixed entry
  for either UUID. Base-free compilation and readiness omit the body.
  Companion data still requires a body codec. The existing SQL target
  patch rules for 8.5 remain closed.

## Color and font values

The complete metadata scan found a single automatic code, zero. The 2.20
control has one StyleItem `{3,4,{0}}`. Each newer CF has one StyleItem,
one PaletteColor and three EnumValue occurrences of `{4,4,{0},4}`.
The native text is `auto`. The shared color reader also retains the
previously supported `-1` encoding on a stored-row round trip. XML cannot
distinguish those encodings. Mode 5 still denotes a palette index, including
index zero for `pal:FirstBrand`.

| Direct EnumValue tuple | Native Color | Count per build |
| --- | --- | ---: |
| `{4,0,{0},0}` | `#000000` | 1 |
| `{4,0,{16777215},0}` | `#FFFFFF` | 1 |
| `{4,1,{15},1}` | `win:ButtonFace` | 1 |
| `{4,2,{1},2}` | `web:AliceBlue` | 1 |
| `{4,3,{-1},3}` | `style:FormBackColor` | 1 |

The direct colors use the existing BGR, Windows, web and built-in style
vocabulary. An EnumValue requires a singleton payload. Custom StyleItem
UUIDs, unknown codes and mismatched modes remain errors. Designer 2.20
cannot represent an explicit non-automatic EnumValue color. The EDT
admission rules are unchanged.

Both sets of 196 StyleItems have 183 color values (six RGB, 30 Windows,
146 web and one automatic), nine borders and four fonts. The typed value
class determines the XML value independently of the declared style type.
Each build contains one absolute font with this payload.

```text
{8,0,831,100,0,0,0,400,0,0,0,0,0,0,0,0,"Arial",1,100,0}
```

Joining source XML, native XML and inflated CF descriptors by UUID gives
four fonts among 196 StyleItems in each of the three samples. Only the
absolute font in each 8.5 source specifies `lineHeight="0"`. Native XML
omits it and retains all other attributes. The corresponding 8.3.27 font
has no such attribute in either tree and ends at scale 100 in storage
(revision 7, mask 575). The 8.5 mask adds bit 256 (575 + 256 = 831)
and the zero follows scale. These samples establish only explicit zero
for absolute fonts. They do not establish a nonzero encoding or a
`lineHeight` layout for other kinds.

WindowsFont, StyleItem and AutoFont each occur once per sample with mask
zero and the exact tail `1,100`. None carries a further field.

## Other model differences

* All 5,135 forms and 25 common forms per build have matching interface
  mode codes and XML spellings. Both 2.22 form and template records end
  in action 1. The 2.22 native headers use revision 4 with an empty manual
  check list and missing-object action 3. The corresponding extension
  settings do not appear as properties in the combined native trees.
  In 2.22 the variant ledger marks 400 such cases written. They cover
  ActionOnConfigurationObjectMissing (370), ActionOnConfigurationExtensionChangeError
  (20), DefaultExtensionPropertyCheckAction (5), TypeReductionByConfigurationExtensionMode
  (4) and ActionOnExtendedConfigurationObjectsMissing (1). The combined
  descriptor rows cannot verify these independent settings.
* Reports use revision 20 with 19 fields (246) and revision 21 with 20
  fields (247). The reference checks covered AuxiliaryVariantForm and,
  on 2.22, MainAnalyticsSystemSchema. All 22 Queue records in 2.22 use
  revision 0 with nine fields. Transactioned, ProcessingPortionSize and
  AutoProcessing agree with XML. Both profiles have seven PaletteColors.
* Configuration uses revision 76 with 77 fields or 79 with 81 fields.
  The eight auxiliary references are nil, captions empty, the window and
  migration pair is `1,1`, and interface mode is Taxi. The 2.22 option
  map keys 103 through 100 carry `0,0,1,1`. The final zero projects to
  DynamicDataRestructuringUseMode Use.
* The generator marks three CommonModule.Client cases, four configuration
  SynchronousExtensionAndAddInCallUseMode cases and one DefaultConstantForm
  case as lost in each build. These names do not occur in native metadata.
  No new aliases or extension-only rules follow from these rows.

## Verification boundary

The sample checks read existing data only. Rust formatting and the
physical-adapter policy guard were checked locally. Compilation, Clippy,
Rust tests and product export/bootstrap reruns remain unverified. The
existing 2.20 parity measurements were not repeated.

A build host with the fixture submodule initialized can run these focused checks.

```text
cargo test --locked -p ibcmd-metadata-model external_source_forms_keep_the_bare_record
cargo test --locked -p ibcmd-metadata-model default_form_reference_checks
cargo test --locked -p ibcmd-ir --lib enum_value_colors_use_revision_four
cargo test --locked -p ibcmd-ir --test style_storage --test application_descriptors --test simple_flat_mdobjects
cargo test --locked -p ibcmd-rs --lib active_document_ --no-default-features
```
