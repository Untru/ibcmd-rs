# Language Tool reference notes for #783

## Inspected artifacts

The Eclipse bundle registry for the installed EDT 2026.1 includes the following
Language Tool components. The list identifies the reference build for these
observations. It does not define an ibcmd-rs input profile.

| Bundle | Version | Role inspected |
| --- | --- | --- |
| `com.e1c.langtool` | `2.1.3.v202607090722` | Dictionary and context storage |
| `com.e1c.langtool.v8.dt.translator` | `2.0.100.v202607090722` | Translation provider for an EDT project |
| `com.e1c.langtool.v8.dt.bsl.i18n` | `2.0.100.v202607090722` | Module preprocessing and resource keys for `NStr` |
| `com.e1c.langtool.v8.dt.cli.api.impl` | `1.1.302.v202607090722` | Language Tool CLI commands |

Use `javap -p -c -constants -classpath <core-bundle.jar> <class>` locally to
reproduce these observations. The command uses the installed reference
bundle. The repository stores the observations and fixture expectations.

## Localized literals and template properties

The installed BSL bundle's `BslUtils.getNlsLocalStrings` produces an empty
map when the platform's parameter-string parser rejects a literal.
`NstrContentProcessor` leaves that literal intact. Its
`NstrContentTypeComputer` can also recognize localized literals without a
builtin call. The translator uses contextual dictionary keys to identify
these literals, including `Method.<method>.Var.<name>.NStr.<text>.Lines`
for the measured assignment cases.

`DcsFeatureKeyComputer` derives a field folder's key from its
`dataPath` under `DataSet.<dataset>.Folder` and a calculated field's
key from its `dataPath` under `Calc`. A saved native 8.3.27.2214
configuration confirmed that identical local strings at one duplicated
dataset-field key receive the same translations.

The measured Moxel dictionary uses one-based `Formats.<index>.Content`
keys. A format with identical input and display strings receives the same
translation in both properties. The pipeline's
`translationProperties/fillEmptyInterfaceTranslationFromSource` preference
fills missing template translations using the source language.

The EDT `V8MoxelSerializer.writeColumnsMerge` writes the whole-column
sentinel, column start, optional width and optional column-set identifier.
Its output has no height property. The 8.3.27.2214 archive confirmed this
for a merge whose EDT source supplied a redundant height. The compiler
fixture also checks that the cell-range merge retains its height.

The EDT 2025.2.3 rights UI leaves out the default attribute-rights
control for adopted roles. In the measured 8.3.27.2214 archive, such a
role stored the false default even when the EDT rights source contained
true. Compilation applies that rule to the role's flag and preserves the
explicit grants.

| Class in `com.e1c.langtool` | Observed behavior or constant |
| --- | --- |
| `internal.storage.DictionaryFileStorageProvider` | Uses the `common` segment and the `.dict` extension. |
| `internal.storage.ContextFileStorageProvider` | Uses the `trans` segment and the `.properties` extension. |
| `internal.storage.StorageSettingsManager` | Uses `.settings/translation_storages.yml` and a storage-order setting. |
| `storage.dictionary.DictionaryFormatFactory` | Recognizes `dict`, `dict-regex` and `po` as format identifiers. The file grammar and profile support require separate fixtures. |
| `internal.storage.ProjectTranslationReader` and `common.StringUtils` | The inspected lookup walks the configured storage list, checks storage eligibility for the feature and the requested storage types, and returns the first nonempty value. A null or zero-length value does not terminate this lookup. Whitespace alone is nonempty at this point. The file readers may normalize stored data before this method sees it. |

On an isolated EDT workspace, `1cedtcli -data <workspace> -command help`
listed `lt:list-storages`, `lt:generate-strings`,
`lt:import-language-projects`, `lt:convert-language-project`,
`lt:convert-languages` and `lt:synchronize`. A subsequent help script
completed with exit 0 on EDT build `2026.1.2.2` with Java `17.0.16`.
`lt:list-storages` accepts one EDT project and optional external language
projects. `lt:generate-strings` provides separate switches for model and
interface collection and names the target storage by ID. These probes verify
command registration and argument availability.

A smoke probe imported a copy of the repository's
`tests/fixtures/file-infobase/tiny-xml` Designer fixture into the isolated
EDT workspace, then queried the storages. Run these commands in one EDT
session with the fixture copy at `<fixture>`:

```text
import --configuration-files "<fixture>" --project-name TranslationReference --version 8.3.27 --build true
lt:list-storages --project-name TranslationReference
```

The script exited with code 0. Its output listed `context:interface`,
`context:model`, `dictionary:common-camelcase`, `dictionary:common` and
`dictionary:common-interface`. This list confirms the available storage
IDs for the project. It does not measure lookup precedence or an applied
translation. The paired translation and rebuild measurements remain open in
`tasks.md`.

## External interface storage on EDT 2026.1.2.2

A separate synthetic configuration has an English default language and
Romanian and Russian interface values. Its two common modules have the same
English synonym, `Order`, and each exports a method named `Heading` with
the source expression `NStr("en = 'Order %1'")` after externalization.
Before externalizing, their synonyms and BSL strings carry different
target values. Generate the source in a new directory with the included
fixture helper. Its optional `--english-source` flag produces an equivalent
Designer baseline with EN-only strings for Rust tests.

```text
python openspec/changes/add-configuration-translation/evidence/interface_fixture.py create tests/fixtures/file-infobase/tiny-xml <fixture>
```

In a disposable EDT workspace, run:

```text
import --configuration-files "<fixture>" --project-name InterfaceReference --version 8.3.27 --build true
lt:convert-languages --project-name InterfaceReference --languages [Romanian Russian] --language-project "<empty-path>/TranslationDictionaries" --storage context:interface --save-interface-to-storage true
export --project-name InterfaceReference --configuration-files "<export-dir>"
```

The external project binds to the source via `Parent-Project:
InterfaceReference` in `DT-INF/DEPENDENT.PMF`. The `.tlx` descriptor under
`src/Languages/<name>/` keeps the original language UUID, language code and
`INTERFACE_ONLY` option. On the EDT source side the tested synonyms and BSL
literal keep only English.

The following rows are representative Romanian output. Russian uses
analogous files with a `_ru` suffix. The path after `src/` carries object
and resource context. This matters when method names and source strings
coincide.

| File relative to the external project | Entry |
| --- | --- |
| `src/CommonModules/OrderLabels/OrderLabels_ro.lstr` | `Synonym=Comanda` |
| `src/CommonModules/ShipmentLabels/ShipmentLabels_ro.lstr` | `Synonym=Expediere` |
| `src/CommonModules/OrderLabels/Module_ro.lstr` | `Method.Heading.NStr.Order\ %1.Lines=Comanda %1` |
| `src/CommonModules/ShipmentLabels/Module_ro.lstr` | `Method.Heading.NStr.Order\ %1.Lines=Expediere %1` |

In this profile Language Tool uses `.lstr` for both the metadata synonym and
the BSL translation. The file starts with `#Translations for: interface`.
The space inside the BSL key is escaped, while spaces in the values remain
literal. Treat the file extension and key shape as profile evidence.
Search for `.nstr` in an additional profile or fixture before claiming
compatibility with that representation.

The installed code also declares a legacy storage called
`context:interface-bsl-legacy` with the `.nstr` extension. Renaming one
synthetic `Module_ro.lstr` to `Module_ro.nstr` in the otherwise unchanged
EDT 2026.1.2.2 project resulted in no Romanian value for that module in the
default export. The 2026.1.2.2 profile uses the observed `.lstr` route.

The default Designer export from EDT 2026.1.2.2 restored all three language
variants of each `NStr` call, with the expected distinct Romanian and Russian
values and the same `%1` placeholder. For these two common-module synonyms,
the exported XML kept the English value only, although the external files
contained the Romanian and Russian values. The XML verification therefore
compares module resource strings with the export and checks the synonym
values in the external resources. A different field or reference workflow
needs separate evidence before extending that comparison. The helper's
`verify <edt> <dictionary> <export-dir>` command checks the observed output.

## Managed form context

A separate native smoke run added the repository's synthetic common form to
the multilingual fixture and gave its two titles a Romanian value. For one
control and one attribute with the identical name `ПолеHTMLДокумента`, the
external project produced separate keys in
`src/CommonForms/ДополнительноеОписание/Form_ro.lstr`:

```text
Attribute.ПолеHTMLДокумента.Title=Detalii
Item.ПолеHTMLДокумента.Title=Detalii
```

The form descriptor had a separate `ДополнительноеОписание_ro.lstr` with
`Synonym=Detalii`. The Designer form body lives at
`CommonForms/ДополнительноеОписание/Ext/Form.xml`, and the EDT form body
lives at `src/CommonForms/ДополнительноеОписание/Form.form`. The measured
dictionary identity for both is `CommonForms/ДополнительноеОписание/Form`.
The default Designer export kept the English title values. The external
entries provide the values the Rust writer must apply for these properties.

## Common interface dictionary and lookup at export

After externalization, run:

```text
lt:generate-strings --project-name InterfaceReference --languages [ro] --storage dictionary:common-interface --fillup FromSourceLanguage --collect-model false --collect-interface true --check-translations-in-any-available-storage false
```

The generated ordinary text resource is `src/common_ro.lsdict` in the
external dictionary project. It has a `#Translations for: common-interface`
header. One entry, `Order\ %1=Expediere %1`, covers the two identical source
strings in the common dictionary. The contextual files keep distinct keys
by module path.

Set that common value to `Rezerva %1`. Empty the right-hand side of the
Romanian `Module_ro.lstr` entry for `ShipmentLabels`, leaving
`OrderLabels/Module_ro.lstr` as generated. Export the project again. On the
tested profile, the latter module kept `Comanda %1` in Romanian. The former
had no Romanian variant. The result was the same for common keys
`Order\ %1` and `order\ %1`. This is an observation about default export
from this configuration. It does not establish general dictionary case
rules or the lookup chain of different translation commands. The helper's
`verify-priority <export-dir>` checks this output.

The same project was then exported separately with each order in
`.settings/translation_storages.yml`. The settings file contained the `read`
list only. Both orders produced English-only `NStr` values for both modules.
The result differs from the implicit profile, and store eligibility under
that explicit configuration is unverified. The Rust test
`storage_preferences_preserve_domain_order_and_common_segments` in
`crates/ibcmd-translation/tests/lookup.rs` verifies model storage order and
interface-domain filtering. `resource_for_the_call_site_wins_over_identical_source_text`
in the same file verifies contextual and common interface lookup. These
exercise the Rust resolver independently of the default EDT export.

```yaml
read:
  - dictionary:common-interface
  - context:interface
```

Run the standard Designer export into a fresh directory for this order and
again with the list reversed. Use `verify-priority <export-dir>
--explicit-read-only` for each result.

The two orders were also tried in a fresh EDT 2026.1.2.2 workspace with
both store definitions present. The definitions matched the
`context` and `dictionary` blocks in `StorageOrderProbe.java`, including
the file extensions and common filename. Both Designer exports exited 0
and left the two `NStr` calls in English, although the separate contextual
entries and common entry contained nonempty Romanian strings. Therefore
the Designer export is measured separately from the reader preference.
The isolated storage-reader probe exercises the installed Language Tool
`ProjectTranslationReader` with the bundle's YAML loader and actual
eligibility checks. The two store entries explicitly declare the context and
common dictionary profiles. The Eclipse workspace services, key and storage
responses are test doubles. The single context key is an interface `NStr`
with source `Order %1`.

| Configured first store | Context response | Common response | Reader selected |
| --- | --- | --- | --- |
| `context:interface` | `Comanda %1` | `Rezerva %1` | `Comanda %1` |
| `dictionary:common-interface` | `Comanda %1` | `Rezerva %1` | `Rezerva %1` |
| `context:interface` | empty or absent | `Rezerva %1` | `Rezerva %1` |
| `dictionary:common-interface` | `Comanda %1` | empty | `Comanda %1` |

Run the probe with Java 17 and the installed EDT plugin directory from
`bundles.info`. This is an optional reader-level observation alongside the
separate Designer export above.

```text
java -Dfile.encoding=UTF-8 --class-path "<edt-plugin-directory>/*" StorageOrderProbe.java
```
The reference bundle's ordinary dictionary index
(`StringDictionaryData`) was also checked in isolation. For a key inserted
as `"  Заказ  "`, a lookup of `Заказ` returned `Order` with either flag.
A lookup of `заказ` returned no value with case matching enabled and
`Order` with it disabled. An explicit empty record returned a zero-length
value, while a missing key returned null. This checks the dictionary index
and the configured setting independently of the Designer export route.
Run `java -Dfile.encoding=UTF-8 --class-path <core-bundle.jar> CaseProbe.java`
from this directory with Java 17 and the bundle identified above.

## Model and extension smoke probes

For model synchronization, use the fixture helper's `create --russian-model`
mode. It sets the Russian default language and script variant, adds a method
`Заголовок` to each module and a call to `OrderLabels.Заголовок()` from
`ShipmentLabels`.
Externalize English and set the `.tlx` option to `MODEL_AND_INTERFACE`.
The source project's `DT-INF/ModelEnglish.tpx` declares the translated
project `ModelEnglish`, the default language `English`, interface
language `Russian`, and the English script variant.

Generate model entries with:

```text
lt:generate-strings --project-name ModelReference --languages [en] --storage context:model --fillup FromSourceLanguage --collect-model true --collect-interface false
```

The external project produced `src/CommonModules/<module>/<module>_en.trans`
with a `Name` key and `src/CommonModules/<module>/Module_en.trans` with a
`Method.Заголовок.Name` key. Both types start with `#Translations for: model`.
Set the two module names to `OrderMessages` and `ShipmentMessages` and the
methods to `OrderCaption` and `ShipmentCaption`. Run:

```text
lt:synchronize --project-name ModelReference --languages [en] --cache-keys true
export --project-name ModelEnglish --configuration-files "<export-dir>"
```

The exported tree set `ScriptVariant=English` and
`DefaultLanguage=Language.English`, kept both source module UUIDs, and
rewrote the reference to `OrderMessages.OrderCaption()`. The two same-named
source methods were renamed independently. For the collision probe, set both
module names to `OrderMessages`. Language Tool exited successfully but the
export contained two registrations of `OrderMessages` and one metadata
file. The Rust contract requires rejecting that collision before publication.
Run the helper's `verify-model <export-dir>` on the translated tree and add
`--collision` for the duplicate registration case.

With the first module's contextual name and method values explicitly empty,
the output kept their source names even with a hand-written
`src/common_en.dict`. That result does not attest the common-model provider's
configuration or file selection. Use the measured contextual path for
model parity, with common lookup verified separately.

The synthetic XML `TranslationProbe` extension (version `1.0.0.1`) was
imported with `--base-project-name ExtensionBase --version 8.5.1`. Its EDT
`PROJECT.PMF` retained `Base-Project: ExtensionBase`, its root kept the
extension version, and the adopted Russian language kept the base-language
UUID in `extendedConfigurationObject`. Language Tool listed the same
five storage IDs for this extension. This probe exercised source admission
and base binding, ahead of extension translation and rebuilt CFE checks.

## Offline paired regression inputs

`offline_pair.py` generates an English-source configuration and bound
extension in both formats, a single RO dictionary project owned by the
base, `expected.json`, and `ibcmd-rs.toml` with one saved interface
profile per format and owner. Both modules start with the same English
synonym and literal `NStr`, then resolve to different Romanian values by
context. The extension inherits the dictionary and Romanian language from
its base. The fixture verifies both UUIDs and the reference to its borrowed
language. It exercises source translation and leaves native compilation to
the separate native probes.

With the `ibcmd-rs` binary containing the translation command on `PATH`,
run from this evidence directory in PowerShell:

```powershell
python offline_pair.py input-pair
$env:IBCMD_RS_CONFIG = (Resolve-Path input-pair/ibcmd-rs.toml).Path
foreach ($wire in @('designer', 'edt')) {
    New-Item -ItemType Directory -Path "translated-pair/$wire" -Force | Out-Null
    foreach ($owner in @('PairBase', 'PairExtension')) {
        ibcmd-rs translate --translation-profile "$wire-$owner" --target-language ro --strict --output "translated-pair/$wire/$owner"
        if ($LASTEXITCODE) { throw "translation failed for $wire/$owner" }
    }
}
python offline_pair.py input-pair --translated translated-pair
python interface_fixture.py verify-parser
```

The paired check passed all four source/owner combinations. The separate
native UI probe imported Rust-translated Designer XML into 8.5.1.1529 and
compared 15 language values after CF export. The bound extension CFE
preserved both translated language values, its version and the borrowed
language UUID. See [the native UI results](https://github.com/Untru/ibcmd-rs/pull/804#issuecomment-7316518572).

## Nested forms and template resources

Register the synthetic `CorpusList` catalog from the repository's
`tests/fixtures/native-export-commands/owned/recursive` fixture in the
multilingual Designer configuration. Add EN, RU and RO synonyms to its
`ListForm` descriptor, import the configuration into EDT, and use the same
`lt:convert-languages` invocation with a new external project. The form
descriptor's `Form.ListForm.Synonym` key is in
`src/Catalogs/CorpusList/CorpusList_ro.lstr`. An item label from the form
body was written to `src/Catalogs/CorpusList/Forms/ListForm/Form_ru.lstr`.
In EDT the descriptor lives inside the catalog's `.mdo` under `<forms>`.
Designer stores the same descriptor separately at
`Catalogs/CorpusList/Forms/ListForm.xml`.

For the resource probe, register the `CovModernSheetBuiltinFont` common
template from `corpus-modern-spreadsheet` and a report with the
`dcs-core` synthetic schema as its `MainSchema` template. Supply a Romanian
variant for the first static MXL cell, a field title in dataset `Rows`, the
title of parameter `Caption` and the presentation of variant `Main`. Import
into EDT and externalize RU and RO with `--storage context:interface
--save-interface-to-storage true`. The Romanian dictionary output was:

| Source asset in EDT | Dictionary key | Value |
| --- | --- | --- |
| `CommonTemplates/CovModernSheetBuiltinFont/Template.mxlx` | `Row.0.Cell.0.Content` | `Acoperire` |
| `Reports/FilterProbeReport/Templates/MainSchema/Template.dcs` | `DataSet.Rows.Field.Name.Title.Content` | `Nume` |
| Same schema | `Parameter.Caption.Title.Content` | `Legendă` |
| Same schema | `Variant.Main.Presentation.Content` | `Principal` |

Each dictionary was named `Template_ro.lstr` next to the matching resource
path. Designer XML stores both resource types under `Ext/Template.xml`.
The default Designer export contained the English originals. The Romanian
values remained available in the dictionaries. This probe establishes
resource addressing and extraction. Reapplying the values and rebuilding
CF/CFE are separate checks.

The BSL key calculator also addresses calls by the variable on the left of
an assignment. A call in a nested argument uses the same
`Method.<name>.Var.<variable>.NStr.<text>.Lines` context. For a property
assignment, the variable is the root of the property path. A method-level
key remains eligible when the assignment key is absent for that language.
Assignments to declared parameters use `Param` in place of `Var`. A
module-level `NStr` can have a context entry without any `Method` prefix.
When forming the context key, the BSL key calculator replaces no-break
spaces with regular spaces. The literal and the dictionary key are preserved.

EDT interface context dictionaries compare keys without case by default.
The `key_case_sensitve` option under `context.interface.settings` enables
exact matching. Within one file the last matching property is the effective
entry, including when its value is empty.

`BslNStrPreprocessingVisitor` computes the column of the opening quote with
`BslUtils.getNodeIdentation`. The prefix length is measured in UTF-16 units,
each tab counts as four positions, and the length is rounded to the nearest
multiple of four to obtain the number of tabs. Existing continuation-line
indents are consumed in order and the last indent is reused for added lines.

For EDT's Interface setting `fillEmptyInterfaceTranslationFromSource`, the
BSL preprocessor fills missing or empty selected variants from the source
literal after dictionary lookup. An existing nonempty inline variant remains
eligible if the dictionary has no value. The metadata importer looks up the
selected language in the dictionary and uses the inline source value when
the localized metadata field has no corresponding translation. This applies
to a role synonym even when no context file exists for that role.

In a spreadsheet with a matching context dictionary, including a dictionary
with no entries, `fill-from-source` rebuilds the selected target variants.
A missing cell translation uses the source text, and a target-only variant
is removed when the cell has no source text. If that clears the last variant,
the localized element stays present with an empty value, without indentation
left over from the removed entries. A spreadsheet with no matching
context dictionary retains its embedded variants. A parameter-filled cell
can carry editor text in the EDT model. The packed cell stores the parameter
and has no localized static label.

## Paired measurement cases

Start with an EDT project and a Designer XML dump of the same configuration
and extension. Include a managed form and module, and keep translations in
an external project. Capture resolved values and logical addresses from
each mode and retain only minimal synthetic evidence.

| Case | Controlled inputs | Record |
| --- | --- | --- |
| Storage precedence | Different values for one key in two eligible storages, then reverse the configured order | Selected value and selected storage |
| Empty and missing | An empty entry followed by a populated entry, a whitespace value, and a missing entry | Parsed form, fallback and final property or call behavior |
| Case and escaping | Keys that differ only by case, literal Cyrillic and escaped values | Selected entry with the relevant project setting and decoded value |
| Context | Two identical labels in different objects and same-named module resources under different owners | Source path, logical address and selected entry for each format |
| Resource storage | Metadata and BSL entries in the observed `.lstr` format and a default-route suffix probe for legacy `.nstr` | Resource key, source value, translated value and unaffected languages |
| Model conversion | A reference that crosses into an extension and a same-scope rename collision | Target symbols, preserved identities and surfaced diagnostics |

## Coverage of this reference

| Surface | Measured on EDT 2026.1.2.2 |
| --- | --- |
| Designer import and EDT project | Imported a synthetic multilingual configuration and generated a separate external language project. Designer fixture generation and the comparison script are included. |
| BSL interface resources | Export reconstructed contextual RU/RO `NStr` variants. The context/common conflict and empty-entry experiments concern the default export path. The isolated reader probe resolves both eligible providers in the configured order and selects the first nonempty value. |
| Metadata UI | Common-module and common-form synonyms externalized, as did separate item and attribute titles on the common form. A nested form synonym was stored in its parent catalog dictionary. Default Designer export kept English for the common modules and common form. Further element types need field-specific probes. |
| Model names and BSL | `.trans` updated two module names, two method declarations and a bound call. A repeated-target experiment exposed a lossy oracle result, which ibcmd-rs must refuse. |
| Extension identity | Imported with the base project, checked the adopted language UUID and version, and listed available storages. Translating a bound configuration/extension pair and loading the rebuilt CFE are part of #790 and #793. |
| MXL, data composition and additional resources | A static spreadsheet cell and three data composition properties have measured dictionary keys. The corresponding Designer assets and default export were checked. [PR #805](https://github.com/Untru/ibcmd-rs/pull/805) records paired Rust apply and re-apply. Native acceptance of the full translated archive is tracked in #793. |

[Language Tool scenarios](https://its.1c.ru/db/content/edtplugins/src/topics/t000004.html) ·
[EDT CLI script and command reference](https://edt.1c.ru/dev/ru/docs/plugins/dev/cli-script/)
