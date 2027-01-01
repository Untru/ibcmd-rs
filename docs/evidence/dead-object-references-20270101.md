# References to deleted objects in configuration exports — 2027-01-01

Refs #1648 and #1646. A configuration can keep a reference to an object that it
no longer contains. Native `ibcmd` exports most such configurations. This page
records what it writes in each place and how `ibcmd-rs` was compared with it.

In the examples, `D` is a UUID that the configuration does not contain.

## Scope and builds

- Subject: a synthetic main configuration (no extension) of 72 files with 82
  places that hold a reference. Every variant breaks one stored UUID.
- Native file infobases: `ibcmd` 8.3.27.2214, 8.5.1.1621 and 8.5.4.2145. For the
  82 places all three builds write the same XML.
- `ibcmd-rs`: `cf export` of the `.cf` that native saved, on 8.3.27.2214 and
  8.5.4.2145. The build was `24b1c75c6`, a merge candidate for CI that holds
  this change up to `1bfa2f6db`.

Result of the comparison on each of the two builds:

| Variants | Count |
| --- | ---: |
| All | 117 |
| Native exports, and `ibcmd-rs` writes an equal tree | 106 |
| Native exports, and `ibcmd-rs` differs | 0 |
| Native refuses to export, so there is nothing to compare | 11 |

All 82 places are equal in every variant that native exports. The configuration
without broken references is equal too. Trees are compared byte for byte, except
`ConfigDumpInfo.xml`.

One adjustment applies to the comparison. In the `.cf` given to `ibcmd-rs`, and
in the native tree, live values of `DefaultInterface` and
`AdditionalFullTextSearchDictionaries` were cleared, except in variants that
break these two properties. The adjustment dates from a run with an earlier build
that refused both properties. The result above therefore does not cover their
live values.

## How the variants were made

1. A configuration in which every reference is live is imported by native
   `ibcmd` and saved as `.cf`.
2. In one storage row of the `.cf`, one occurrence of the target's UUID is
   replaced with `D`. One variant is made for each stored occurrence of the
   target, so there are more variants (117) than places (82). Some places share
   a target, and a few variants repeat the same patch.
3. Native `ibcmd` loads the patched `.cf` into a file infobase, exports it to XML
   and saves it again. `config apply` is not run. Ten variants were also exported
   after `config apply --force`, with the same result.

Some occurrences are not references: they are the target's own declaration, or an
entry in a list of the configuration's objects. The latter is where native
refuses.

## What native writes

| Kind of place | Places | Native XML |
| --- | --- | --- |
| **Bare UUID:** entry of an object list (13) | `Catalog.Owners`, `Catalog.BasedOn`, `Document.RegisterRecords`, `DocumentJournal.RegisteredDocuments`, journal column `References`, `FunctionalOptionsParameter.Use` (object; dimension), `FilterCriterion.Content`, `Sequence.Documents`, `Sequence.RegisterRecords`, `Subsystem.Content`, `Configuration.DefaultRoles`, `Configuration.AdditionalFullTextSearchDictionaries` | `<xr:Item xsi:type="xr:MDObjectRef">D</xr:Item>` |
| **Bare UUID:** single property (24) | `DefaultObjectForm`, attribute `ChoiceForm`, `Document.Numerator`, `Group` of an object command and of a common command, `FunctionalOption.Location` (constant; resource), `CommonAttribute` (`ConditionalSeparation` of a content item, `DataSeparationValue`, `DataSeparationUse`, `ConditionalSeparation`), `AccountingRegister.ChartOfAccounts`, `ChartOfAccounts.ExtDimensionTypes`, `CalculationRegister` (`ChartOfCalculationTypes`, `Schedule`, `ScheduleValue`, `ScheduleDate`), `CharacteristicExtValues`, `BusinessProcess.Task`, `Configuration` (`CommonSettingsStorage`, `DefaultReportForm`, `DefaultStyle`, `DefaultLanguage`, `DefaultInterface`) | `<Numerator>D</Numerator>` and the same shape for the other tags |
| **Bare UUID:** type (11) | attribute type (one of several; the only one; was a characteristic; was a defined type), `CommandParameterType` of an object command and of a common command, `FilterCriterion.Type`, `DefinedType.Type`, `EventSubscription.Source`, `ChartOfCharacteristicTypes.Type`, type of a predefined characteristic | `<v8:TypeId>D</v8:TypeId>`, also where `<v8:TypeSet>` was |
| **Bare UUID:** module method (2) | `ScheduledJob.MethodName`, `EventSubscription.Handler` | `D.MethodName` |
| **Bare UUID:** command interface and home page (6) | visibility role, command group (with `GroupsOrder`), `SubsystemsOrder`, home page form, home page role, subsystem in the configuration's command interface | `<xr:Value name="D">`, `<CommandGroup>D</CommandGroup>`, `<Group>D</Group>`, `<Subsystem>D</Subsystem>`, `<Form>D</Form>`, `<Subsystem name="D">` |
| **`0:UUID`:** field path (8) | characteristics `TypesFilterField`, `DataPathField`, `ObjectField`, `ValueField`; `DataPath` of `ChoiceParameterLinks` and of `LinkByType`; `DataLockFields`, `InputByString` | `<xr:Field>0:D</xr:Field>` and the same value in the other tags |
| **`0:UUID`:** command (3) | standard command of a deleted object, common command, `CommandsPlacement` | `<Command name="0:D">` |
| **`0:UUID`:** picture and colour (2) | picture of an object command, style colour taken from a style item | `<xr:Ref>0:D</xr:Ref>`, `<Color>0:D</Color>` |
| **Characteristic source** (2) | `CharacteristicTypes from`, `CharacteristicValues from` | `from="D"`; the source's fields lose their names too, see below |
| **Value pair** (4) | `ChoiceParameters` and `FillValue` of an unknown type; `FillValue` of a known type whose enum value or predefined item is gone | `D.00000000-0000-0000-0000-000000000000` for an unknown type, `TypeUUID.D` for a known one, as `xr:DesignTimeRef` |
| **Dropped entry** (7) | `ExchangePlan` content, `FunctionalOption.Content` (object; attribute), `CommonAttribute.Content` item, role rights (object; attribute), `Style.xml` item with an unknown key | the whole entry is absent, without a message |

No place exports as an empty value. An empty value appears only after import, see
below.

### Refusals

Native export refuses all 11 variants in which the broken UUID is an entry of a
list of objects: the configuration's own list (9 variants) or a list of
subordinate subsystems (2). The export fails with "Нарушена целостность
структуры конфигурации" (the configuration structure integrity is violated).

### Side effects on files that hold no broken reference

- A missing characteristic source: its standard fields are written as the stored
  number, its own attributes and dimensions as `0:<field UUID>`, although the
  fields themselves still exist.
- A deleted default style: colours in `Style.xml` that name live style items are
  written as `0:<item UUID>`.

Standard field numbers, measured on 8.3.27.2214 for a missing source (the same
text in each of the nine field positions; `-1` in the `MultipleValues*` fields
still means "not set"):

| Missing source | Field and number |
| --- | --- |
| Catalog | `Code` -2, `Description` -3, `Parent` -4, `Owner` -5, `IsFolder` -6, `DeletionMark` -7, `Ref` -8, `Predefined` -10, `PredefinedDataName` -13 |
| Document | `Number` -2, `Date` -3, `DeletionMark` -4, `Ref` -5, `Posted` -7 |
| Information register | `Period` -2, `Recorder` -3, `LineNumber` -4, `Active` -5 |

### A value that exists but belongs elsewhere

A separate small configuration, 8.3.27.2214 only, not part of the 82 places. A
`FillValue` of type `CatalogRef.A` holding an item of catalog B, or of type
`EnumRef.E1` holding a value of `E2`, is written as the pair
`TypeUUID.ValueUUID`. The type is the one stored in the value; the name of B or
`E2` is not written. These cases were not compared again with the `ibcmd-rs`
build above.

## Native import of that XML

The next export after import was measured on 8.3.27.2214. Hand-written forms
were tried on 8.3.27.2214 and 8.5.4.2145; the results listed are those of
8.3.27.

- 55 places: the XML imports, and the next export is the same.
- 7 dropped entries: a bare UUID written by hand is accepted and dropped in six.
  `Style.xml` rejects it as an unknown style element.
- `ConditionalSeparation` of a `CommonAttribute` content item: import accepts
  `D` and returns `<xr:ConditionalSeparation/>`.
- 19 places are rejected by integrity checks, although `--load` takes the same
  data: `DataLockFields`, `InputByString`, `Document.RegisterRecords`,
  `DocumentJournal.RegisteredDocuments`, `Sequence.Documents`, both
  `FunctionalOption.Location` cases, `DataSeparationValue`, `DataSeparationUse`,
  top-level `ConditionalSeparation`, `FilterCriterion.Type`, `DefinedType.Type`,
  `ExtDimensionTypes`, the four `CalculationRegister` properties,
  `CharacteristicExtValues`, and the type of a predefined characteristic.

The spelling matters. Native import rejects `<v8:Type>D</v8:Type>` in place of
`TypeId`, `0:D` in object lists, and a bare `D` for field paths, commands and
pictures. It rejects `<Color>D</Color>` on 8.3.27; 8.5.4.2145 accepts it and
exports `#@0:D`.

## What `ibcmd-rs` requires before writing these forms

In a full export a missing name is not enough. The object must be proved absent:

- the export covers the whole configuration and has its full inventory;
- every declared row was decoded;
- the UUID is not nil and is not a known object, inline child, type or value.

A target that is declared or stored but unreadable stops the export, and so does
a target of a wrong kind (a live picture used as a command group). A deleted
value of an existing type also requires that the owner's list of values was read
in full. Selected exports by object or file name cannot prove that a
subsystem member is absent and refuse the export. With a verified full
inventory, `--sync` writes the same reference as a full export. An incomplete
inventory stops sync before it can replace files or advance the checkpoint.

Role rights and `ExchangePlan` content are an exception: an entry whose object is
not known is omitted even without that proof, with a warning when some declared
rows could not be decoded.

## Known only by analogy

These are rules in the code without a native measurement of their own:

- `Configuration.DefaultSearchForm` follows `DefaultReportForm`: both refer to a
  common form.
- Pictures of common commands and subsystems follow the picture of an object
  command (`0:D`).
- Standard field numbers of other characteristic source kinds, and of any kind on
  8.5.x except a catalog's `Ref` (-8), come from the schema tables.
- A deleted value of a known type in `ChoiceParameters`, fixed arrays,
  `TypesFilterValue` and standard attributes is written as the same
  `TypeUUID.D` pair as in `FillValue`.

## Not measured

- Form bodies, composition schemas, spreadsheet documents and pictures inside
  them.
- Extensions.
- Predefined data of charts of accounts and of calculation types; the legacy
  `Interface` object.
- A style item that refers to another style item: native import rejects even a
  live one.
- Fonts and borders under a deleted default style.
- External data source commands with a deleted target.
- `ibcmd-rs` on 8.5.1.1621, and `ibcmd-rs infobase config export` or
  `mssql-dump-config` against native for these variants.
- `ibcmd-rs cf bootstrap` and `infobase config import` of these forms against
  native import.

## How to repeat

The measurement scripts and the synthetic tree are not part of the repository.
The steps are:

1. Build a configuration with one live reference in each place listed above.
2. `ibcmd infobase config import`, then `config export` and `config save`. This
   is the base tree and `.cf`.
3. For each stored occurrence of a target: inflate the row (raw DEFLATE), replace
   the 36 characters of the UUID with `D`, deflate it, append it to the `.cf` and
   point the table of contents at it.
4. Load the patched `.cf` with native `ibcmd` into an empty file infobase, run
   `infobase config export` and `infobase config save`.
5. Run `ibcmd-rs cf export SAVED.cf OUT --platform=BUILD` and compare the two
   trees, leaving out `ConfigDumpInfo.xml`.

Regression tests for the rules are in
`crates/ibcmd-dump/src/mssql_dump/model_export/absent_references.rs`,
`tests/export_base_sync.rs`, `tests/export_notes.rs` and
`tests/file_infobase.rs`.
