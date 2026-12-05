# Frozen FunctionalOption location domain and order, 2026-12-04

Read-only inspection of the retained release acceptance native exports.
No native tool was executed, no typical database was opened or modified,
and no application descriptor names/UUIDs/source fragments were copied here.
The census read only FunctionalOption descriptors, declared root and their
referenced store descriptors. All selected bytes matched the independently
retained `native.sha256.tsv` records, including referred store descriptors.

| Exact profile/corpus | Options | Selected descriptors plus root | Historical manifest hash matches |
| --- | ---: | ---: | ---: |
| BSP 8.3.27.2214 | 74 | 143 | 143 |
| BSP 8.5.1.1529 | 74 | 143 | 143 |
| ERP 8.3.27.2214 | 1084 | 1884 | 1884 |
| ERP 8.5.1.1529 | 1084 | 1884 | 1884 |

Historical release receipt identities (`retained-acceptance-2156`):

| Corpus | Native receipt SHA-256 | Native tree SHA-256 |
| --- | --- | --- |
| BSP 27 | `47731ff37b5d8e47a001e1b34bbdcbc3c7ad8737f4a089ecb6312f1ed961a960` | `243d0ef2b4ef3488dee9a84cbc6e506123ba12bca7ccebbe246422b608e6bc77` |
| BSP 85 | `079e9c97f4ec4808226c40f042aa445ff544cc0e6f7af60574ffb9cc7d9d8dca` | `f0532f0a0f2b7011185cc9990cb37b07c9de97270a1125531c785c663583bf94` |
| ERP 27 | `e152d559b0270db89bceb652331e4b45031a9913bbb6b6ec96e1a12832d28469` | `8ab30d98a24c91b1de34ed78920d40e745e4a57b7a65c6abab9e0117631a0a49` |
| ERP 85 | `70a8c61ba5128f1284517394b969662bb6822daecdce10b6838937e2641071c7` | `048d1597ff8e02ae592dd44e67eec916cb4050314e1b8b2c4932c73bc5b20bd9` |

All 2,316 descriptors had a nonempty Location and `PrivilegedGetMode=true`.
The two platform exports have identical location-type/content counts per
corpus; every resolved store member was unique, every type declaration read.

| Storage and source type | BSP empty | BSP nonempty | ERP empty | ERP nonempty |
| --- | ---: | ---: | ---: | ---: |
| Constant Boolean | 15 | 51 | 183 | 606 |
| Constant datetime | 1 | 0 | 3 | 0 |
| Constant string | 2 | 0 | 2 | 0 |
| Constant EnumRef | 0 | 0 | 1 | 0 |
| InformationRegister.Resource Boolean | 1 | 3 | 41 | 200 |
| InformationRegister.Resource EnumRef | 1 | 0 | 2 | 0 |
| Catalog.Attribute Boolean | 0 | 0 | 4 | 41 |
| Catalog.Attribute string | 0 | 0 | 1 | 0 |

The independent preserved real 8.5 native-export controls add further
programmatic scalar coverage: 76 and 121 option descriptors, respectively,
with no unset Location; four and six non-Boolean locations, all empty
Content. The latter includes a Constant decimal and a direct Catalog
string Attribute. Both historical `native-export` steps finished exit 0
and the manifests are complete (`c34450191e1ccda19c06c31d41bc3e1dc4d743cf4d1262a891fd26e6808e3288`,
`58f12868425dd47c15171313bf377d059e4bffbf7bc047c4a4607c619e265191`).
These are historical domain observations, not a new native source run.

## Exact profile privilege and owner-order controls

The native clean-room `initial-constant-functional-option-4bfa721c0e` /
`empty-options` control has two separate options, same location and empty
Content. After replacing only the respective own identity and name, the
complete native raw descriptors are equal-length and differ by exactly one
character: privilege slot `0` or `1` at the end of the measured payload.
Their SI registry flags are both `(0,0)`; inverse cache is exactly empty.
Applied row snapshot SHA-256s: 27
`c4a328432265f8b5ca2435121185412e99ac9c82f7b581e95d98d28156c815ba`;
85 `ba3e18ddda2ef4126246bc19f92e17360e4aec53db69424e6c182e33ed65b198`.

The separate native many-owner order controls (14 options each) show that
their registry positions exactly follow the authored root family list,
each option UUID occurring once in the SI stream. The 12 options selected
for a shared visible target retain their relative root order in the native
inverse cache, not UUID/name sort. The captured exact expected/actual
inverse order receipt is identical for both profiles: SHA-256
`c6c2b3c487d028c8b85d86f50a540a9b6ac746093c2f8f348bc3cdf4bf06e5c0`.
The native 27/85 manifests are respectively
`78fb728a4cb85f39d5c5458561c0e29d0a2373a49b6b8d3cbe79fe2e3a23252e` and
`1bb089c4bb6b961681cbb0c8319ea82a8c4f11a38293d937923e926067ebe2bb`.

These exact initial controls establish the raw descriptor/registry/cache
rule; retained inverse/repeat and held backend proofs are still required.
No unset/disabled Location witness was found in the selected complete
native exports; do not infer its valid runtime semantics.

## Retained privilege/order implementation checks

The generated complete first/retained graph regression
`functional_option_retained_privilege_and_order_bind_exact_registry_and_inverse`
first failed on the previously unrepresented privilege field; after binding
the exact measured bit it failed independently on the rejected same-family
order. It then passed all six transitions (privilege-only, order-only,
combined, each profile) comparing complete fresh expected registry/cache,
MSSQL candidate/bound proof and portable held publication, unchanged
physical schema and drained stage. No physical store migration is involved.

The own-only File regression
`file_infobase::retained_functional_option_privilege_and_order_roundtrip`
failed with `Configuration.xml` in the compiler's exact readback mismatch
before a stage was written. Commit `86f9d6ca4244566c9c2014c1a6f6835366ecb55b`
adds closed root-order detection and a typed source child census before
the existing membership-list projection; no readback guard is removed.
The actual compiled integration test passed **1/1** on both profiles:
combined edit import/apply/export exact, repeat preserves the complete
File image and inverse source readback exact. All source I/O was performed
with ibcmd-rs and empty platform PATH, in disposable small test bases.

The compact SQL harness now has `--scenario order-privilege`, checking
privilege-only, authored option order-only and combined inverse, exact
complete source, relative SI order and inverse-cache ordering, physical
catalog/application/DBNames and repeat preservation. Dry-run binds both
profiles and both SQL backends against the exact candidate. Actual sealed
SQL evidence and full affected policy/CI review remain required; 6-fo-order
is not yet checked.

## Programmatic/Catalog store implementation checks

Two first-publication regressions originally refused the historically
valid empty-Content string and generated scalar/Catalog cohort with
`functional option requires a boolean store`. The new shared planner
classifies the exact lowered single scalar type and requires Boolean
only for visibility Content. Numeric/date/string/EnumRef programmatic
stores and direct Boolean Catalog attributes are admitted; a non-Boolean
visibility list remains refused. Exact first metadata owner and type
resolution is unchanged; no new relation is allocated for the option.

Retained locations bind the complete old/effective closed descriptor,
direct Catalog attribute or register resource membership, exact unchanged
owner/field allocation, published logical store and held physical table.
Catalog reference type and programmatic EnumRef target are bound to the
unique generated identity and actual NamesTables/DBNames/database schema;
the EnumRef target's physical relation is also included in the held proof.
Adding visibility Content to an existing empty option requires the same
held Boolean store proof even when Location does not change. Other
retained properties and unsupported store families remain guarded.

The complete local config-apply FunctionalOption subset passed **6/6**,
including twenty generated direct Catalog/Constant/register scalar and
EnumRef membership transitions across the two profiles, exact physical
table guards, negative non-Boolean activation and held-census positive
activation, in addition to existing stale/alias/cache/drift tests. The
prior negative privilege example was replaced by an explicitly unproved
mixed Comment change because the exact privilege slot now has its own
positive test; stale and duplicate controls remain unchanged. Complete
initial bootstrap **212/212** passed, affected crate all-targets clippy
`-D warnings` passed, physical adapter policy passed without a baseline
change and OpenSpec 1.6.0 strict validation passed.

The new compact SQL scenario `programmatic-catalog` generates six XML
files per profile (27,951 and 28,972 bytes), initial programmatic option,
negative non-Boolean activation with unchanged stage and own reset, exact
retained Catalog Boolean visibility transition, inverse and no-op repeat.
The generator XML parse preflight passed on both profiles.

The permanent File test
`file_infobase::functional_option_programmatic_and_catalog_location_preserve_populated_rows`
passed **1/1** (both exact profiles, 11.48 seconds in the local debug
integration harness). It own-creates and applies a non-Boolean string
Constant location with empty Content, writes a real string value and two
separate Catalog records with distinct Boolean attribute values, verifies
every physical field/index definition and each index against all live rows,
then refuses visibility activation against the existing string location
without changing any staged database byte. The typed Location+Content move
to the direct Boolean Catalog attribute succeeds, with exact source
readback; the inverse restores the empty cache and exact previous source.
DBNames, physical definitions and all populated rows remain unchanged;
no-stage repeat preserves the complete File image. No platform invocation.

All four actual File FunctionalOption regressions also passed together:
retained Content, ordered privilege, Boolean membership/Location, and the
populated programmatic/Catalog transition. The independently relevant
clean-room combined Coverage CF regression initially expected the legacy
bare root reference to be reproduced literally. The prior native root
alias evidence establishes the actual qualified spelling. Commit
`975e8a64327af8f2036da5f34a42a196e0199639` leaves the authored bare input
and both distinct owned Form references intact, and checks full output
descriptor bytes against the exact qualified declared Configuration name.

## Actual SQL backend cycles (2026-12-04)

The four order/privilege and four programmatic/Catalog SQL cases now
have successful own-only receipts, with no platform invocation.

| Scenario | MSSQL 27 | MSSQL 85 | PostgreSQL 27 | PostgreSQL 85 |
| --- | --- | --- | --- | --- |
| Privilege, order, combined inverse | PASS | PASS | PASS | PASS |
| Programmatic string, refuse visibility, Catalog location, inverse | PASS | PASS | PASS | PASS |

The first PostgreSQL 27 order case used clean `0f7bb6a1b96cc2c871154946e4240e8e36976354`,
binary SHA256 `6e9037abf1a61eb5761df4965ff960f81059b92b043bb11656412a9cefab06e5`,
receipt `own-functional-option-stores-sql-0143887c31814bfe937148c6dccfd5aa/manifest.json`,
SHA256 `7ae0cb50ac50a2bf0c3167032b9ad11eae9f2146c7d210b071f7a190a3e2b1a7`.
The remaining seven cases use clean `0c8b470d5625b362b4c8a9dba25940da4d14edfd`,
binary SHA256 `edf34855a1e85dd7c1821dbb48504d80817ca5d3133b0bf3772b4273580f877a`:

| Receipt under the lab root | SHA256 |
| --- | --- |
| `own-functional-option-stores-sql-e31ff60094d04607b8875bf9e4402804/manifest.json` | `9fda44e9b81047b11da67f526a223a3005763f43b06762c29f4027f25a458716` |
| `own-functional-option-stores-sql-fbde00344ce44c1fad1af469adaff20b/manifest.json` | `6fa088ac4d3a5b8aae138a7d1108b1b3fb94b79086fc78cb6447292122e3ebff` |
| `own-functional-option-stores-sql-50fa77c40ac2436bb65f056675c9f0b4/manifest.json` | `9c5ef17a6d8a2a5a18d86fd38ad2cb8be216c4323c5acbfae2b9e0c100b443ae` |

Every case had its candidate database dropped and absence verified; the
immediate cleanup removed 38,479,799 bytes of case scratch plus all six
generated source seeds. Complete source readback, ordered/inverse caches,
held physical catalog/application state, unchanged negative preimage,
reset, repeat and inverse are covered by the respective scenarios.
The programmatic SQL cases use the own-initialized store state; populated
application store preservation is independently proved by the File
regression above and still needs an actual populated SQL run.

### Populated SQL stores

The expanded generated harness in `cb4a2840682b11cd8f162beb7fe5c810ecc8d9ab`
binds the complete exact catalog of the compact Constant and Catalog
relations before DML, using the existing disposable-target custody guard.
It sets the single Constant to a nonempty string and inserts two Catalog
rows with different identities and opposite Boolean attribute values.
It verifies that only the two declared application relations changed.
All four populated SQL runs with the same sealed `0c8b470d5` product
binary passed the unchanged non-Boolean-activation refusal, reset,
Catalog Boolean visibility location, complete inverse and repeat with
exact source/cache readback, unchanged schema and every populated row.
Receipt `own-functional-option-stores-sql-1e7c6a98c14a4ff0a19cc810d4252ad3/manifest.json`,
SHA256 `00eaf1d1b307e0d021d3c37cf3c5f1a43fc86de21d8d82e55faab69e8701b3a3`.
All four owned databases were dropped and absence verified; 18,672,400
bytes of case scratch and both generated seeds were removed.
This closes the measured programmatic/Catalog store preservation lane;
the additional scalar variants have typed first/retained planner tests,
not independent native or exhaustive populated SQL parity for every
possible store type. Unmeasured nil Location remains outside this proof.
The corrected own-only `combined_functional_option_preserves_qualified_form_references_both_profiles`
passed **1/1** on both exact profiles (98.97 seconds in the debug harness).

## Fresh unified candidate (2026-12-05)

Re-ran both scoped SQL scenarios on the same clean platform-free binary
`b958f5af57670f8aa6c01e89a2a8640b858504c5`, SHA-256
`f954758062e016bdab7eaca3d09ec60f0450a5b68a42f0761041d1b3b9196943`.
The commands use `tools/own-functional-option-stores-sql.py` with
`--scenario order-privilege` or `--scenario programmatic-catalog`, each
backend/profile separately and the sealed identity and owned-target guard.
All eight completed successfully, including 20 positive transitions and
four intentional non-Boolean visibility refusals with unchanged preimage
and own reset. The four programmatic runs retain two populated Catalog
records with opposite Boolean values and one nonempty string Constant;
physical schema and unrelated data remain exact. No native invocations.

| Scenario | Backend / profile | Manifest under lab root | SHA-256 |
| --- | --- | --- | --- |
| order-privilege | MSSQL 27 | `own-functional-option-stores-sql-cdce6d8c53e04f0b84ef4d8a139d3b03/manifest.json` | `5ce3aa6ed6ae4da58018ee279b5fd7cd20d884a6b8f68cc025a2de87536739da` |
| order-privilege | PostgreSQL 27 | `own-functional-option-stores-sql-6b229686df3641aaad8e978c77dcf7e8/manifest.json` | `69da56f119779fcfea01030e8971767c9f33cccd3ed8c5a13d5c39463fb19466` |
| order-privilege | MSSQL 85 | `own-functional-option-stores-sql-2d5de604481e44aeb47b24f2b3dd9529/manifest.json` | `27ef5f6555307b1593e54c87c1016c4741eff5d8777fa9ea18a43e23afb310d1` |
| order-privilege | PostgreSQL 85 | `own-functional-option-stores-sql-a42f88bb48924dd294922fefcb7c1b81/manifest.json` | `e9333110dd7419827eeeaeae16c2b1118db48ccfa3b89c1146d873cd3fec7b22` |
| programmatic-catalog | MSSQL 27 | `own-functional-option-stores-sql-eb5761933ef245939666af23e7d3e16b/manifest.json` | `73ba44b69cc39452caf9b9067c858137693ffd60c2156a2dafef381472474790` |
| programmatic-catalog | PostgreSQL 27 | `own-functional-option-stores-sql-3ba114f6439e4d46bfc58da155d30a61/manifest.json` | `28b1a921bdba61e10416f8aa5c0ee8631028ead990ab78a93337ebee1fbd7694` |
| programmatic-catalog | MSSQL 85 | `own-functional-option-stores-sql-20c011a31dca47f1a2618437ec56bb38/manifest.json` | `106ca4816befd571dfb06584db08c227f514bb0a2f61ff3a8bd391a5dffd8311` |
| programmatic-catalog | PostgreSQL 85 | `own-functional-option-stores-sql-261191f59cec481984b5f025e9c5fc5e/manifest.json` | `f576aea9459b6422ed50c59459442d13df8cae0256a910e4b085701635313fe4` |

All eight owned databases were dropped and their absence independently
verified, their generated source seeds and case scratch removed immediately
after each case (39,713,672 bytes total, excluding physical DB files).
Retained compact manifests, minimal logs and normalized census snapshots
total 40,034,243 bytes; these substantiate the exact preservation checks,
not full database copies. No garbage remains from this matrix.
The measured 6-fo-order / 6-fo-programmatic lanes are confirmed on the
unified candidate; unmeasured nil/disabled and other store classes remain
separate requirements. Full project CI and issue #817 closure are not implied.
