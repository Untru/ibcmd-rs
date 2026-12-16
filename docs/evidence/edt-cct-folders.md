# Nested predefined characteristic groups (#1200)

The public synthetic chart is CovTemplate in
`tests/fixtures/1c-fixtures/tools/coverage/trial_inputs/reports/ChartOfCharacteristicTypes`
at corpus commit b04c9592debd493eed1f526f3adf9d2628756d65 (original run at 9eaf4a6ad1fc305f10e448415b59f9a3ef654deb).
The setup function in `crates/ibcmd-edt/tests/cct_folders.rs` adds a root folder,
a nested folder and one String(10) leaf. No customer data was used.

## Model rule

The independent model here is EDT 2026.2.2+21, metadata bundle
19.1.0.v202610211527 (SHA-256
c858ebf22e63297f1463f5a9b6f9a2309c5c209f784ef3b6e331ecdce2c69694).
This is a model check only. No installed EDT 2025.2 import is claimed.
In MdClassPackage.Literals, CHART_OF_CHARACTERISTIC_TYPES_PREDEFINED_ITEM__TYPE
has multiplicity 0..1. On a fresh MdClassFactory predefined item, getType()
returns null and eIsSet(type) is false both before and after setIsFolder(true).
Multiplicity alone cannot distinguish the cases. The validator
ChartOfCharacteristicTypesValidator.checkPredefinedCharacteristic descends
into content for a folder. For a non-folder it passes the item's type and
the chart's description to ValidationUtil.isTypeDescriptionSubsetOtherTypeDescription,
which accesses both type lists. A missing leaf description therefore cannot
be supplied from its owner. An explicit empty description is a separate input.

The upstream codec change in #1244 accepts an omitted description on an
explicitly marked folder. No additional input normalization is used here. The original source stays unchanged.
The return spelling is canonical `<type/>`. The original absence is not a
byte-preserving round trip. Extension adoption and the vendor tree are unchanged.

## Measurements

Windows x64, runtime declaration 8.3.27, EDT 2025.2 profile and XML 2.20.
Release v0.0.6-alpha at 7352a72dd6856d2a495bb050e113532b58c9886a,
Windows executable SHA-256
11c55dd0e86ba0c0179b52d4f520f24d2f100086432eebc3559ae971713d4a99.
Original base d6e96a548d105c3d3cb88ea60a3083e9bcc784f4. Updated measurements
use c811e9af83b9d13771d78ee6ef9bd135c3fdb7e2 including #1244.

| Nested input | Release and base | Updated |
| --- | --- | --- |
| Folder with explicit empty type, typed leaf | success | success |
| Folder without type, typed leaf | exit 2, missing type and 12 uncovered cells | success |
| Explicit folder, leaf without type | exit 2, missing type | exit 2, missing type |

Failures left no output directory. In this example the 12 uncovered cells
are downstream of the interrupted traversal. An additional unknown field
still fails independently. The 2992 cells in the Linux report #1189 cannot
be classified from counts alone. To check that case, provide the anonymized
failing items/content ancestry with ordered children, folder markers,
type elements and the owning chart's type description.

Run the regression on both memory and directory APIs with
`cargo test --locked -p ibcmd-edt --test cct_folders`. It compares disk output
with the memory result and checks owner UUID, nesting, item IDs, codes and
the actual type and qualifier after returning to EDT. Re-reading this project
must reproduce the complete XML tree.

For each binary and a fresh copy PROJECT of the fixture, insert the setup
function's predefined block immediately before the chart closing tag.
Use a fresh destination for each conversion.

```text
cargo build --locked --no-default-features -p ibcmd-rs
ibcmd-rs convert PROJECT XML --source-format edt --target-format xml --source-profile edt-2025.2-xml-2.20 --target-profile xml-2.20
ibcmd-rs convert XML BACK --source-format xml --target-format edt --source-profile xml-2.20 --target-profile edt-2025.2-xml-2.20
```
