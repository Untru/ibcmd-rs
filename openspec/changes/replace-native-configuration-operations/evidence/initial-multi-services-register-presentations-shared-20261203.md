# Multi-owner integration services, register presentations and chart common fields

## Native controls

Twenty fresh clean-room File infobases, built from the pinned public fixture
commit `5c77f42be7cf67ea5dace3d57ed7fff27e42cf00`, were independently created,
imported, applied and saved as CF with the platform on both 8.3.27.2214 and
8.5.1.1529. All inputs are generated metadata; integration services have empty
addresses and no children or external connections. The immutable lab cohorts
have a prepared/source manifest, staged and applied `.1CD`, complete raw
row/physical descriptor readback, uncompressed DBNames/DBSchema and all 16
`.si` service rows, CF, exact native/reader executable hashes and logs.
Read-only semantic inventories independently verified every manifest artifact:

| Cohort | Cases | Semantic inventory SHA-256 |
|---|---:|---|
| `initial-first-publication-remaining-gaps-2ca5a57570` | 8 | `a24aa4886c6b8380c1995ff35847ffcdbdf62082d71798b4eb464e52968f5ab9` |
| `initial-first-publication-remaining-gaps-4073742fb1` | 2 | `214c95f2837ec095513d018010c5a8fd1fa8316b4e7b546aa7bf2535a24fc428` |
| `initial-first-publication-remaining-gaps-e28759576b` | 2 | `a18374911132884ab8faf4bf92b8efba9e5e473edcb2f249d62d899457b10ab7` |
| `initial-first-publication-remaining-gaps-7058d41512` | 8 | `8e4210b40f1b887dc7fde121685a330aa67143e948dba7b17db060e853b07ead` |

### Multi-owner IntegrationService

Three unrelated owners in nonalphabetic root order receive consecutive
`IntegServiceSettings`, `IntegServiceMsgBody`, `IntegServiceExtMsgBody`
triplets (55–57, 58–60, 61–63 in the mixed cohort), in the same DBNames and
DBSchema order on both platforms. Registry follows root order; the one Manager
`TypeIndex` slot per owner follows the native UUID hash iteration of that
collection, independently verified with distinct identities. The prior
single-owner decoder/required descriptor checks remain; the measured triplet
rule does not impose an arbitrary owner count.

### Accumulation-register presentation order

Two ARs (balance and turnover), a catalog and a recorder with nonempty list,
extended list and explanation text establish the complete native presentation
sections, including multilingual text and CRCRLF storage for a physical CRLF.
The exact complete native Synonyms row SHA-256 is
`e1d032c6b4f90748730009ec86a46f1f52e079e468ab987d73bf497d64916f4e` on both.

A second cohort forces eight distinct owner UUIDs into the same hash bucket.
With eight entries there is no bucket growth; observed output is exactly the
reverse of insertion. The measured initial class insertion order is therefore
InformationRegister → AccumulationRegister → ChartOfCharacteristicTypes →
ChartOfAccounts → AccountingRegister → ChartOfCalculationTypes →
CalculationRegister → BusinessProcess. Native Synonyms byte digest on both:
`228676873c20b0de5bef858f45c830e7389404d737afa246a2241586c8f9f817`.
This proves AR belongs immediately after IR in *initial* presentation
insertion; the historical incremental class order is not changed.

### First-use chart common fields

Each of the three chart families independently allocates its sole physical
owner at 53, then the applying common field at 54. The mixed cohort gives
each chart a distinct plain common field, declared in a different order, and
places the neighboring integration, calculation, accounting, information,
accumulation, sequence and business-process physical families in the graph.
Both profiles agree exactly:

* calculation chart: first-use Fld 65 after service/bot allocation and before
  calculation register 66;
* account chart: first-use Fld 67 after calculation register 66 and before
  accounting register 68;
* characteristic chart: first-use Fld 83 after sequence main/boundary 81/82.

An additional two-chart action-period cohort establishes order inside the
calculation member phase: CKinds53, CKinds54, Fld55, CKindsDN56, Fld57. Thus
allocation is per owner and before its displacement relation. Reuse remains
global: do not allocate the same Fld again if an earlier applying owner
already assigned it. Counting includes chart-only common fields in the existing
checked allocation bound. Indexed, separated and unrepresented shared field
semantics still require independent evidence.

### Native reserved DBNames numbers and the calculation reference domain

The first-use whole-image replay additionally exposed reserved numbers
unrepresented in DBNames rows. Eight no-shared chart-only controls confirm
the rule is per chart owner, not per common member. One characteristic or
account chart has main 53, Consts54, header 55. A single action-period
calculation chart has CKinds53, CKindsDN54, gap55, Consts56/header56. Two
owners of each family, without any shared field, have main/displacement
allocations 53–59, two pre-Consts gaps 60/61, Consts62, and four post-Consts
gaps 63–66. The complete native public Coverage image independently has
74 Catalog and 12 calculation-chart owners, highest previous assigned
number 462, first scheduled job 549 (86 reserved numbers before jobs),
Consts558 and header590 (16 characteristic and 16 account chart owners).
Count and reserve these exact chart phases without fabricating table rows.

`LeadingCalculationTypesRow.CalculationType` is a single generated chart
reference when the configuration has one chart, and an untyped composite
property when multiple chart reference types exist. `DisplacingCalculationTypesRow`
always references the owning chart when present. This semantic type domain
is not a restriction on the number of charts; both cases are tested.

## Verification

On base `65161d06d32b0f76a662b0c04c77ff1e66304c49`, the permanent tests fail
for the intended old semantic refusals: multi IntegrationService, unknown AR
presentation family, first common field for each chart (including calculation
displacement). The implementation preserves existing singleton layouts,
generated identity checks, unrepresented descriptor rejection, old non-chart
allocation and verified earlier shared reuse; it changes only the measured
native phases.

* `cargo test --locked -p ibcmd-restructure-engine --test bootstrap`: 172/172
  passed, including the exact native whole-row presentation digests, three
  independent integration owners, explicit chart-only Fld positions and
  action-period displacement order, old zero-code and descriptor corruption
  refusal tests. The chart-only counter and monomorphic leading-reference
  regressions separately went red on `a91345f7c` for the intended missing
  counter reservations and nillable singleton reference.
* `cargo fmt --all --check` and `tools/validate-physical-adapter-policy.ps1`
  passed, with no policy baseline changes or additional allowances.
* First exact whole-image planner replay: both 3 IntegrationService / AR /
  catalog / document controls were byte-exact in DBNames, DBSchema, all
  16 SI rows and staged-to-active promotion. The chart first-use controls
  advanced to complete schema and cache generation; extra native reserved
  DBNames counters and a monomorphic calculation-chart XDTO row remain to
  be resolved before claiming their whole-image exactness. The cross-family
  collision cohort also exposed unrelated business/task reference cardinality
  and HelpProps/TypeIndex insertion-order gaps. The initial replay records
  those differences rather than excluding them or reporting a false PASS.
  After the independently measured chart reservation and singleton type
  fixes, the 20-case replay is exact in 16 cases (all eight first-use/multi
  controls, two displacement controls and six isolated no-shared controls).
  The two multi-chart-only cases now differ only in TypeIndex class order;
  the two eight-family cases have exact DBNames and presentation cache,
  with the separate BusinessProcess HeadTask cardinality and HelpProps/
  TypeIndex class-order differences remaining. The next integrated replay
  must resolve these, not silently discard the four cases. Exact linked
  reader/helper SHA-256 `59eb917b93d8ce094a6d928e3dc7813a532c217631c1478bd56deca20904a5e1`;
  per-cohort `replay-chart-final.json` digests (table order above):
  `bb34f34c8814131a51ee3dd5554346b7e6625999f9917603c268170f02b3f3fb`,
  `1a8cae4e26371b32d48a900a5b4135440faa6b816d9c58d2ee694458d423eb26`,
  `bd1267f35cc0d7b3581e81fea6b489e01d497ff3f3929398f1a981a30e8ad30d`,
  `b4e911bd2a5bd6be51d867b2010066046dd5d4021a6e1bb165dbab5ca8a5c2e7`.

The native executables were used only as independent oracles. No runtime
native fallback, external service access, private fixture, new dependency,
or user infobase write is introduced. Real own-backend application and the
broader configuration parity release gates remain separate requirements.
