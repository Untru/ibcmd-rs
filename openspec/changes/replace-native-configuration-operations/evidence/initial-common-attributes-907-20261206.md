# Ordinary first-publication common attributes (#907)

Code checkpoint `9dde210999b5296703a8ed24b07f0fc96c248880`,
tree `bc72a7577cff1f8b8d98ffc350dbba0c0b1f1c44`, based on
`64f9668f7e22b19ab5469d95154481e01efe9533`. Recover the measured
planner rules from `3da6a974c`, `60d04f721`, `70fc531b6`,
`517312f9e` (information registers), `ac13cc273` and
`e64c59812` (accumulation registers). Their independent native
measurements are historical antecedents, not new native executions.

## Failing-first and exact local verification

Before production changes, the new
`initial_common_attributes_follow_physical_owner_first_use` regression
failed all six profile/mode cases with "first-application schema/service
generation for CommonAttribute is not implemented". The old registry
identifier and root full-name splitting also rejected the measured valid
Unicode XML NCName with a hyphen and an interior period; the applicable
invalid NCName is refused without restricting unrelated owner names.

The exact code checkpoint passed:

| Command | Result |
| --- | --- |
| `cargo test --locked -p ibcmd-restructure-engine --test bootstrap common_attributes::` | 4/4 |
| `cargo test --locked -p ibcmd-restructure-engine --lib initial_enumeration_tests::` | 4/4, including exact terminal base64 line and XML lexical controls |
| `cargo test --locked -p ibcmd-config-apply --test first_publication first_publication_common_attributes_share_exact_backend_plans` | 1/1; 48 profile/backend/mode coordinates, 24 valid and 24 explicitly refused |
| `cargo test --locked -p ibcmd-rs --test integration file_infobase::own_file_first_common_attribute_publication_xml_and_cf_both_profiles --no-default-features` | 1/1; 12 actual independent first File publications, 20.05 seconds |
| `cargo clippy --locked -p ibcmd-restructure-engine -p ibcmd-config-apply -p ibcmd-xml --lib -- -D warnings` | Passed |
| Formatting, staged diff check and physical-adapter policy | Passed; baseline unchanged |

Both profiles are 8.3.27.2214 and 8.5.1.1529. The portable synthetic
test proves the same typed application relation definitions, initial
rows, published schema and 16 SI plus DBNames for all three timestamp
domains, also rendering both SQL dialects; successful plans bind the
preimage and failed plans leave it unchanged.

The real own File CLI test uses only small clean-room source controls:
automatic common attributes across Catalog/Document/InformationRegister/
AccumulationRegister, a plain indexed common attribute across ordinary
Catalog/Document/AccumulationRegister, and a document/catalog
additional-order index. Each profile/cohort is applied once from XML
and once from an independently created CF database. It verifies the
same 17 service payloads and published schema predicted by the held
plan, complete active-row payloads, empty stage, file index readback,
the original file preserved as backup, no-op repeat and exact exported
tree between XML and CF and between staged and active data (the
generation-specific ConfigDumpInfo.xml is excluded from those tree
comparisons). The platform tool is excluded from PATH throughout.

These are local, non-native checks. Actual PostgreSQL/MSSQL execution,
broader first-configuration families and subsequent shared-field
restructuring require separate acceptance evidence. Independent or
simultaneous separation effects, separation references/settings,
unrepresented owner maps, indexed information registers, additional-order
accumulation-register common indexes, indexed totals-splitting combination,
invalid XDTO names/collisions and unbounded physical index keys refuse.
No tenant, security, licensing, native executable or live SQL change is
part of this increment.
