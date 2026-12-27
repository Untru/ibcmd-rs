# Bootstrap package admission

Both `cf bootstrap` routes inspect the source metadata root with the canonical
XML namespace resolver before compiling or publishing. A directory must have
one package root among its root-level XML documents. An explicitly supplied XML
file is inspected as that document; the ordinary CF compiler still requires the
complete source directory. Package selection does not depend on the root file's
name or the requested archive suffix. Nested family and body documents remain
the responsibility of the selected source compiler.

Ordinary Configuration XML continues through the existing CF compiler and
publisher. `NamePrefix` (empty or nonempty) and
`ConfigurationExtensionCompatibilityMode` are shared ordinary Configuration
properties; they do not select Extension XML. Direct extension-only purpose,
adoption and ID-mapping properties (`ConfigurationExtensionPurpose`,
`ObjectBelonging`, `ExtendedConfigurationObject`, and
`KeepMappingToExtendedConfigurationObjectsByIDs`) select Extension XML.
ExternalDataProcessor and ExternalReport select their respective external
packages. Prefix aliases work through expanded names, while a foreign namespace
on a root or a recognized package property is refused. Duplicate recognized
package properties and duplicate Properties blocks are refused too. Legacy unqualified envelopes retain
the existing metadata-envelope contract.

CFE/EPF/ERF builders are not implemented by this change. Those inputs return
`bootstrap_package_not_supported`, with the artifact kind and source root path,
`ok: false`, no publication, and no output archive. A storage-header override or
`.cf` output name cannot turn them into ordinary CF. A Configuration cannot be
published with a recognized CFE/EPF/ERF suffix either. Other CF output suffixes
retain their existing behavior.

This is the first admission atom for issues #437 and #438. It prevents false
success but does not deliver their requested builders. Identity graphs,
scope-specific service entries, CFE configinfo/adoption, external reference
context/copyinfo, body compilation and actual native acceptance remain separate
implementation work. No new source size, file-count or depth quotas are added.

Generated controls are in `tests/cf_bootstrap_package_intent.rs`; XML namespace
controls are in `ibcmd-xml::metadata::package`. They use hand-authored source
strings and actual public CLI commands, with an empty PATH. No foreign fixture,
native executable, SQL connection or existing archive is needed.

The ordinary shared-property regression also exercises generated source → CF →
native XML → both bootstrap compilers → native XML for both `2.20` and `2.21`.
It preserves empty and nonempty prefixes and checks the authored shared
compatibility directly in the generated CF tuple, separately from the native
XML reading edition. An older ordinary root can store 8.3.24 while native XML
reports `ConfigurationExtensionCompatibilityMode` 8.3.27 or 8.5.1 for the target
platform; its own `CompatibilityMode` remains 8.3.24. The control then compares
the complete returned Configuration.xml bytes. It uses the native factory's
Russian script variant; the original English admission controls remain intact.
Explicit extension
purpose and mapping remain refused before publication even alongside these
shared properties. These generated controls do not substitute for acceptance
against retained native platform packages.

The legacy `{68,...}` compiler stores the independent own compatibility in
tuple field 26 and requested extension compatibility in field 43. Distinct
21/24, 19/12 and 10/27 native tuples confirm these coordinates; swapping them
would change the own compatibility when rebuilding XML that names the reading
edition. The base-free compiler's older `{67,...}` layout predates that shared
selector and keeps its own compatibility at field 43. Their native XML
projections use the existing platform policy; package admission does not
reinterpret either value or remove the ordinary property.

## Mobile functionality flags

Both ordinary Configuration compilers read `UsedMobileApplicationFunctionalities`
by name, using the schema's native IDs. XML 2.20 and 2.22 require the complete
ordered list of 38 flags when the property is present. XML 2.21 also accepts
three forms from the 8.5.1.189 XDTO model and generator.

- An empty element explicitly disables every flag.
- A 36-entry list omits exactly `SpeechToText` and `TextToSpeech`. Both are off.
  Later entries keep their IDs, so `Geofences` still has ID 38.
- The generator's short form lists one or two enabled entries in schema order.
  Each must have `use=true`. All unlisted flags are off.

Each entry must have one `functionality` name followed by one boolean `use`.
Permission messages can follow the 36 or 38 flags. They are counted separately
and are excluded from the generator's short form.
The parser rejects unknown, repeated or misordered names, malformed values,
foreign namespaces and other partial lists. Prefix aliases and wholly
unqualified legacy envelopes remain valid. Omitting the entire property
retains the minimal Configuration contract. XML 2.21 export writes all 38 flags
with the selected values.

Generated allfalse, alltrue and mixed controls check physical tuple 53,
including the `{67,...}` trailing TextToSpeech scalar, and full returned XML
bytes through both compilers and both current dialects. Older physical reader
layouts and other property scopes that still admit only evidenced defaults are
unchanged. This source atom does not establish native-platform acceptance or
complete CFE/EPF/ERF builders.

## XML 2.21 projection of older layouts

XML 2.21 projects fourteen 8.5 properties from older Configuration
layouts 67 and 68: eight empty auxiliary form references, empty captions,
and the evidenced navigation, theme, window-opening and migration defaults.
Their schema vocabulary is separate from the global Configuration default
table and the 76 layout. Both public compilers admit this older-layout
projection only at its exact values, after checking expanded names, attributes,
duplicates and scalar content. A nonempty reference or caption, an unknown
enum value, or markup refuses before publication instead of being omitted.
The 76 compiler retains its existing caption and paired-enumeration behavior.

The source XML dialect remains independent of the selected target platform and
the native layout. XML 2.21 does not by itself select a 76 tuple. Generated
round-trip controls preserve the complete returned XML; additional negative
controls preserve both absent and preexisting output files. These controls do
not establish universal native-platform acceptance for 8.5 configurations.

## XML 2.21 root differences reported in [#1436](https://github.com/Untru/ibcmd-rs/issues/1436)

The issue reports that the original 116 cases all stopped at the mobile
list check. The counts below come from the reporter's comparison **after**
expanding the lists to 38 entries. The original matrix was unavailable for
a rerun. The regression tests use generated inputs.

**92 cases exported by both tools.** The comparison used native 8.5.1.189
and `ibcmd-rs --platform 8.5.1`. The release selects the XML 2.21 format
shared by the bundled 8.5.1.1150 and 8.5.1.1529 profiles. There is no exact
8.5.1.189 profile. Bootstrap normalizes these explicit early XML 2.21 names
to the vocabulary used on export.

| 8.5.1.189 input | Canonical XML 2.21 output |
| --- | --- |
| `AuxiliaryDefault*Form` | `Auxiliary*Form` for the eight known empty form references |
| `ClientApplicationWindowsOpeningVariant` | `ClientApplicationWindowsOpenVariant` |
| `InterfaceVersion85ConvertationMode` | `Version85InterfaceMigrationMode` |
| `BinaryDataStorageMode`, `BinaryDataBlockStorageUseMode` | Export omits the default `DontUse` and keeps `Use` when the layout has a slot. Layout 67 cannot store `BinaryDataBlockStorageUseMode=Use`. |

An alias and its canonical name cannot occur together. An explicit
`OpenDataInDialogs` / `DontUse` pair survives normalization. Layouts 67 and 68
project that pair. Layout 76 also stores `OpenDataInTabs` / `Use` and rejects
mixed pairs. When both properties are absent, the 8.5.1 layout 76 writer
keeps the `OpenDataInTabs` / `Use` pair observed on 8.5.1.1150. That differs
from the pair reported for 8.5.1.189.

The 8.5.1.1150 and 8.5.1.1529 bootstrap/export tests use the same XML 2.21
profile. They exercise both explicit pairs and check canonical output names.
This checks the implementation for both build selectors. It does not establish
a native build-specific default. For XML 2.22 (layout 79), omission of both
properties gives `OpenDataInDialogs` / `DontUse`. An empty element counts as
present. Empty or missing individual values fall back to `OpenDataInTabs`
and `Use` respectively before the pair is checked. No separate assignment
of the two physical fields has been established.

| Rule | Where it applies |
| --- | --- |
| Early spelling | XML validation checks names and shape. The root writer also resolves aliases for callers that supply descriptors directly. The presence of an alias identifies that spelling. The version alone cannot identify 8.5.1.189. |
| Older layouts | Layouts 67 and 68 project the 8.5 defaults. Only matching values can be written for the projected fields. XML 2.20 excludes the 8.5 window and migration properties. |
| Storage | Layouts 76 and 79 accept only `0,0` or `1,1` in positions 67 and 68. Both directions use the same schema rule. |
| Mobile support | The parser checks flag names and order. The permission message is separate from the 38 named flags in the controls. The number of entries alone does not establish a valid roster. |

The issue also reports differences in two `CommonForms` files and `ConfigDumpInfo.xml`. Those files are outside the
root comparison and remain unverified.

**1 case accepted only by ibcmd-rs.** The writer can encode the
`CompatibilityMode=Version8_1` sentinel in a current layout. The reported
8.5.1.189 import rejected its combination with `ManagedApplication`.
That combination remains a platform validation gap.

**23 cases accepted only by the platform.** The writer reports unsupported
storage for the following 22 root settings and one standalone content case.
The limits apply to ordinary configurations.

| Reported input | Reason for refusal |
| --- | --- |
| `DefaultRunMode=Auto` | Only extension roots have a known encoding for `Auto`. |
| `UsePurposes` including `MobilePlatformApplication` | The ordinary root writer only maps `PlatformApplication`. |
| `AdditionalFullTextSearchDictionaries`, `StandaloneConfigurationRestrictionRoles`, `RequiredMobileApplicationPermissions` (including `Camera`), `MobileApplicationURLs` | The writer can only preserve empty collections. |
| `DynamicListsUserSettingsStorage`, `URLExternalDataStorage`, `DefaultReportAppearanceTemplate`, `DefaultInterface` | Only empty references have a known representation. |
| `DefaultDynamicListSettingsForm`, `DefaultDataHistoryChangeHistoryForm`, `DefaultDataHistoryVersionDataForm`, `DefaultDataHistoryVersionDifferencesForm`, `DefaultCollaborationSystemUsersChoiceForm`, `DefaultConstantsForm` | The writer can only preserve empty form references. |
| `ClientApplicationTheme=Light`, `MainClientApplicationWindowMode=Workplace`, `MainClientApplicationWindowInterfaceVariant=NavigationTop`, `DatabaseTablespacesUseMode=Use` | The supported values are `Auto`, `Normal`, `NavigationLeft` and `DontUse`, respectively. |
| `InterfaceCompatibilityMode=Version8_5` | No known layout 76 pair represents this value. |
| `CompatibilityMode=DontUse` | The writer has no packed version for this mode. |
| `Content=minimal` (`StandaloneConfigurationContent.bin`) | Export emits `DataExchangeSettings` exactly when there are `UnusedItem` entries. A mismatch would add or drop settings on export. |
