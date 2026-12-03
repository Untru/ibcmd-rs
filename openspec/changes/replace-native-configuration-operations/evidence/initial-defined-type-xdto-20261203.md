# Initial XDTO defined-type domains (#817)

All four independently frozen native Coverage stages (27/85, both process
locales) previously stopped at the first XDTO property using a defined
type identity: the mixed `CovNetworkMixed` definition itself is not a
reference-table type. The native XDTO model proves that its attribute
domain is expanded rather than named as an alias:

| Native property | Property model |
| --- | --- |
| `CatalogObject.CovNetworkConsumer.Mixed` | no type, `nillable="true"` |
| `CatalogTabularSectionRow.CovOwnedDefinedCatalog.Goods.Product` | `type="d4p1:CatalogRef.CovOwnedProducts"` |
| `InformationRegisterRecord.CovDefinedResourceTemplate.TypedValue` | `type="xs:string"` |

The corresponding native complete XDTO row digest is
`50ea84b149151b118b00db21304dcf991b3f8efa9899e026af3b44a93d503b1c`
for 8.3.27.2214 and
`a27ac53d21c60bf5ea74536f6b120a9a7e5f6e68df08271fc1f6b34c32498979`
for 8.5.1.1529 (both locales agree independently).

The initial XDTO reference context now borrows the existing physical
`RefTables` definition graph. The same checked iterative active-path
expansion is used before selecting the property domain. One expanded
primitive/reference remains typed; a mixed domain remains nillable.
There is no clone of the physical type graph, no parallel traversal
algorithm, and no arbitrary alias-depth cutoff. No raw row or source
pattern is rewritten; the native physical type lowering is retained.
Configurations with no defined types preserve the prior direct path.

Do not loosen the independent native **initial import** rule: a
DefinedType whose definition itself contains a DefinedType is invalid
on both requested builds. Two saved native tiny nested controls fail
import, reporting invalid type for the defined alias and constant.
Manifests:

* 8.3.27.2214 `1b930fa39d9892140fc69928486603cb97fb742c11a1ff3653385d73ef45c37e`
* 8.5.1.1529 `e30df339fc9819b942f3ec60013981a8adc3c554aeddc23125799a261b4c6696`

The resolver separately proves recursive graph semantics, not the
admission of an invalid initial source.

## Verification

* Permanent RED `761599451`:
  `cargo test --locked -p ibcmd-restructure-engine --test bootstrap initial_defined_types_expand_to_native_xdto_property_domains -- --nocapture`
  failed on the exact same public Mixed attribute identity as the full
  native stages; RED log SHA-256
  `fb60369e3bd45a503472c05fee16ddbc303abd7d249c946c990eef3af7ad0447`.
  The focused fixture uses public Catalog and DefinedType controls,
  including generated primitive/reference/mixed aliases and a
  native-invalid nested definition refusal.
* Exact fix `cabe8cdf8aa545c6f10442b46ee2f0082d822347`:
  focused GREEN both profiles, log SHA-256
  `aabd48218b7f96c640b5fc096cecb41e663de67fc5111e65bb33b3a6cdd3e05e`.
* `cargo test --locked -p ibcmd-restructure-engine --lib defined_xdto_uses_the_shared_graph_without_depth_or_cycle_guessing -- --nocapture`:
  1/1 PASS; checks 64-node represented graph, primitive, typed reference
  with nullable flag, mixed domain, cycle and unknown identity rejection.
  Log SHA-256 `46e9f5329fd4f28d7b49e1d394d2a92e622e93e5cfc2569c9f35726311a25015`.
* `cargo test --locked -p ibcmd-restructure-engine --test bootstrap -- --test-threads=4`:
  182/182 PASS. Log SHA-256
  `dd3391e18d15de7eecf563926c2f990734aebb60c63e6fca7528fdd365bf3918`;
  sealed exact executable SHA-256
  `831cd4cc3fbc88e5d62b8847946cac55a4acf371c4f287c2b1c5466c51b49801`.
* `cargo test --locked -p ibcmd-restructure-engine --lib -- --test-threads=4`:
  188 passed, 0 failed, 1 existing ignored. Log SHA-256
  `825f9d9eb37b0cf0749c6c4498841faa4db876332f38aef96f87bb0ffca41847`.
* `cargo clippy --locked -p ibcmd-restructure-engine --all-targets -- -D warnings`:
  PASS; log SHA-256 `bf03645ec286dd90d331455cbe689140150b52dcc77ebfed72fe3f2f7d986e8e`.
* Unchanged physical-adapter policy guard PASS; no baseline changes.

The exact linked File comparison reader SHA-256
`a14000e0ba6e7717faaa5e3714f71e10e7d16b9e96fe0a1c02e7be4408a46996`
now admits **all four complete native Coverage stages**:

| Platform (both locales) | Staged rows | New physical relations | DBNames / DBSchema / CONFIG | SI exact | Comparison receipt SHA-256 |
| --- | ---: | ---: | --- | ---: | --- |
| 8.3.27.2214 | 2502 | 341/341 | exact / exact / zero diffs | 15/16 | `4db4fc78cbf20d369725b9e00c8026a1dd7e37b8fe69ecb0aae71a6ff41bdf96` |
| 8.5.1.1529 | 4268 | 358/358 | exact / exact / zero diffs | 15/16 | `43b9b85e1e4ca23fc47ebf5a333d652e79627c4ee43208594b140902e0e3505f` |

XDTO is exact in all four independent comparisons. The sole remaining
service difference is HelpProps: missing native direct/reverse
defined-type uses for physical attributes/sections/owners and a measured
catalog QuickChoice property. These are separate cache semantics, not
covered up or claimed complete here. Live own-backend/CLI publication and
the full integrated parity gate remain required.
