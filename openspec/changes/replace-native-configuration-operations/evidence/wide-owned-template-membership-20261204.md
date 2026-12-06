# Schema-owned Template lifecycle across reference owners (#817)

This increment extends the existing Catalog/Document and Report/DataProcessor
projections to the other seven reference-owner classes with the common
schema-declared Template collection: Enum, ExchangePlan, ChartOfCharacteristicTypes,
ChartOfAccounts, ChartOfCalculationTypes, BusinessProcess and Task. It is not
the complete #817 acceptance and does not change the physical layout of any
of those owners.

## Red evidence and rules

The compact test derives the owners from existing public generated Coverage
scaffolds, including ordered EnumValues, ExchangePlan attributes and tabular
sections, and Task addressing attributes/managed forms and business-process
flowchart controls. It generates new clean-room child identities and typed
TextDocument bodies. Before the change, both exact profiles refused all seven
new families on first and retained publication:

- Enum: `initial enumeration owned children are not implemented`;
- ExchangePlan: `initial exchange plan owned descriptors require their service contract`;
- three charts: `registry-only descriptor has unrepresented child objects`;
- BusinessProcess/Task: `unmeasured business process/task child class`;
- the retained projection: `unrelated row changes in owned Template projection`.

The File CLI then exposed a separate CF overlay refusal for the public
`ChartsOfCalculationTypes/CovCalculationTypes.xml` and `Tasks/CovTask.xml`
scaffolds when adding or removing their ordinary Template. On exact 8.3.27.2214
the unmodified base-free CF exported both owners, and a diagnostic-only
overlay emitted the leaf descriptors, but omitted the two owning descriptors
with `metadata_source.*.unknown.legacy_option_none`. Inspection of the raw
owner rows found the sole collection-content change to be the expected counted
Template identity. The legacy CF adapter had required the template group to
be empty. It now resolves the declared collection using the typed owner
schema and existing canonical reference index; missing/foreign/duplicate
children are refused. The canonical XML writer owns the Template elements,
in the position before Commands. The actual CF overlay verification remains
enabled and there is no production use of an unverified diagnostic file.

The first/full owner binder enumerates all reference metadata layouts and
validates the exact separate descriptor and body before registering them.
Retained membership uses schema child ordering and the complete typed name
graph, including inline and separately stored identities; the unchanged
owner properties and other member collections must match in full. Retained
body replacement is a typed delta even where no descriptor, versions
membership or registry change is needed.

## Non-distributed exchange-plan registration boundary

The mixed SQL plan test originally refused with `retained root leaf requires
no pending registration service work`; the actual File body-only test also
refused `existing application nodes require their shared change-registration
transition`. Existing native owned-fields controls in
`initial-exchange-plan-extra-b5516d089f` show a populated ordinary node
relation and its tabular-section relation without either configuration-change
registration relation. On both profiles `_Node53` has one row,
`_Node53_VT71` has zero, and neither configuration registration table exists.
Node allocation alone is not a distributed plan.
The native registration contract and the existing SQL transactional absence
guard remain unchanged.

The shared projection now records the complete strictly decoded non-distributed
ExchangePlan owner census. The planner requires matching unique Node allocations
in DBNames and no distributed registration allocation or extension book; each
actual executor must bind absence of both `_ConfigChngR` and `_ConfigChngR_ExtProps`
in the locked physical inventory. The portable general structural guard is
unchanged for other operation families. Missing physical absence evidence,
drift in the allocated owners and a distributed descriptor (even against a
contradictory absence observation) are negative controls. Actual distributed
registration publication and populated user/extension/runtime interactions
remain separate acceptance work.

## Tests

```text
cargo test --locked -p ibcmd-restructure-engine --test bootstrap wide_owned_template_lifecycle_on_all_reference_owner_families -- --nocapture
cargo test --locked -p ibcmd-config-apply --lib owned_template -- --nocapture
cargo test --locked -p ibcmd-rs --test integration owned_templates_on_both_exact_profiles --no-default-features -- --nocapture
cargo test --locked -p ibcmd-dump --lib schema_bound_task_and_calculation_chart_templates_refuse_foreign_or_aliased_children -- --nocapture
cargo test --locked -p ibcmd-xml --lib owned_template_fragment -- --nocapture
```

- 14 engine cohorts (seven parameter sets on each exact profile), four first
  states each and 112 directed transitions: absent, descriptor-only,
  populated and replacement-body. Every schema, table definition, seeded
  record, DBNames and unrelated SI payload is invariant; the existing
  projection agrees with the first-publication registry and HelpProps.
- The SQL binder and selected-row routing plus the shared PostgreSQL planner
  pass 16 directed transitions for the mixed nine-owner configuration and
  16 for the two-owner control. The existing malformed-body and new
  distributed/missing/stale registration-preimage controls are green. This
  is planner verification, not a live DBMS transaction.
- Four real File tests pass on each profile, eight first/existing cycles
  overall, including addition/removal and replacement of typed bodies,
  exact export in both directions, all physical relations/rows, unchanged
  HelpProps, inverse registry payload and unchanged no-stage repeat.
- The dedicated legacy reader test rejects missing, foreign and duplicate
  references for both families and both profiles; the shared XML fragment
  writer test confirms atomic refusal of invalid input and child ordering.
  Both pass. The previous checkpoint's complete `cargo xtask check` passed
  37/37 before this increment; the new full check is separate.

## Native-created compact preimage replay — first sealed run

The `wide-templates` replay selects four frozen compact controls:
the `owned-fields` ExchangePlan and the Enum composition on each exact
profile. Both contain actual native data/definitions; the Enum control also
contains a mixed FunctionalOption reference graph. The driver verifies the
input database, snapshot and complete source hashes before and after each
disposable copy. It never runs native during the own lifecycle.

Commit `362f1dd833eae735c1bfdd5fbc1520173c2a8631`, sealed iter binary SHA-256
`d2f281d5cb480c414e4c4151123411f46ed9f4647bf95dc095503097e676ec28`.
Receipt `own-wide-templates-registry-matrix-2d2e5d9b137b4cf184bf5be20e6cfff9/manifest.json`,
SHA-256 `26d771fe6e57d39aba09c83e5e14375ca8cd2eba6ab20a34aef787608cf62f73`.

- The two ExchangePlan cycles completed 24/24 commands, with exact
  forward/reverse XML, all non-service table data/definitions, HelpProps,
  reverse inflated registry and no-stage repeats. Both strict comparisons
  differ only at native versus re-compressed inverse registry bytes.
- Both Enum cycles refused the import before publication because the
  unrelated `FunctionalOptions/CovTemplate_FO.xml` failed CF load verification.
  The diagnostic on a disposable native-created 27 database saved the same
  active CF and compared the two own export routes. The only differences in
  that file were `Configuration` versus `Configuration.Конфигурация` and
  the two owner-qualified form references versus two ambiguous
  `Form.OwnedManaged` names. The native-authored control uses the canonical
  root and owner-qualified references. This is a separate CF reference-index
  defect, not grounds to weaken load verification or drop the mixed case.

## FunctionalOption canonical reference index correction

The failing-first dump regression on the generated descriptor/reference graph
reported `[Configuration.OldName, Form.OwnedManaged, Form.OwnedManaged,
Template.OwnedTemplate]` instead of the root identity and the owner-qualified
Catalog, Document and Template references. The FunctionalOption index now
uses the existing canonical form, template and subsystem index overlay; it
recognizes the Configuration row through the strict root-envelope parser and
uses the canonical root reference. It leaves the other context-specific
configuration aliases and the existing nested child-reference resolver intact.
`cargo test --locked -p ibcmd-dump --lib functional_option_refs` passed 2/2;
`cargo clippy --locked -p ibcmd-dump --all-targets -- -D warnings` passed;
the complete dump crate library suite passed 1361, failed 0, with its one
pre-existing ignored test. The physical-adapter policy guard passed without a
baseline change. A derived combined Coverage round-trip regression exercises
the root and two same-named forms using the already pinned public corpus:
`cargo test --locked -p ibcmd-rs --test integration
combined_functional_option_preserves_qualified_form_references_both_profiles
--no-default-features -- --nocapture` passed 1/1 (both exact profiles).
Strict OpenSpec validation passed.

## Repeated sealed compact replay after FunctionalOption correction

Commit `14ec97e87394a20fd545fdf5003f2234add7f53e`, sealed iter binary
SHA-256 `af411188f435f7dc4badb91675de6d1645648f6fcda312247ef55b13c267d521`.
The identical four frozen native-created preimages were rerun with the
unchanged replay driver and no native process during the own lifecycle.
Receipt `own-wide-templates-registry-matrix-fecffa0564534e5fb41e1fcc8335bfc5/manifest.json`,
SHA-256 `093b21b650f830a6d49f7560fa302383508fdf958cac7c39d70b55804063550b`.

| Platform | Existing native-created control | Commands | Logical | Strict compressed inverse registry |
| --- | --- | ---: | --- | --- |
| 8.3.27.2214 | ExchangePlan owned fields | 12/12 | Exact | Different |
| 8.3.27.2214 | Mixed Enum composition | 12/12 | Exact | Different |
| 8.5.1.1529 | ExchangePlan owned fields | 12/12 | Exact | Different |
| 8.5.1.1529 | Mixed Enum composition | 12/12 | Exact | Different |

All four pass the forward/reverse XML, physical definitions and application
rows, registry transition, forward/reverse HelpProps, empty stage, inverse
inflated registry and unchanged repeats in the manifest. Each has zero XML
diff paths. The strict native-compressed inverse-registry comparison still
differs in all four; the driver correctly returns a nonzero result for this
strict criterion. The preimage is a native-created database, but the new
same-stage native XML oracle has not been run, and this is not a live SQL
measurement. No equality baseline was weakened to admit the replay.

The complete local `cargo xtask check` at the sealed implementation
checkpoint `14ec97e87` later completed all 37 steps, including the entire
root integration suite, Coverage round-trip target and affected crates.
The three required GitHub checks at evidence-only head `1003be086` also
passed (Quality, OpenSpec strict and Offline matrix Windows; Actions run
`47261808703`). These results do not stand in for the final release gate
or independent same-stage database measurements.

## Independent review correction

The independent reviewer reran the targeted engine, SQL, dump, XML and File
suites and the derived functional-option Coverage case. It identified two
portable admission issues: a no-Node pure retained Template body replacement
was being captured by the new structural proof (unnecessarily requiring an
empty extension state), and absent physical registration evidence was
implicitly accepted for a false registration-work flag.

The new regression
`retained_owned_template_body_without_nodes_preserves_the_ordinary_route`
first failed at the SQL binder's expected `None` (ordinary typed-copy route).
After correction it passes both replacement directions on both profiles,
including a settled registered-extension fact in the portable plan. The
ordinary route copies the exact validated body and preserves schema, registry
and HelpProps. The new structural proof is required for actual membership,
descriptor or otherwise unhandled body transitions and non-distributed Node
scope; it now requires **explicit** positive physical registration-absence
evidence on File/PG. The SQL routing hint does not fetch a closed graph for a
no-node retained-only body copy with an empty deletion marker. All 20
`existing_registry_leaf::` tests pass, including wide-Node membership and
body replacements and the negative controls for missing or false absence.

The remaining native same-stage comparisons of the added child variants,
live SQL transactions, additional structural owner variants, combined
registration/security/runtime migrations and the rest of the command suite
remain open. The generated child variants reuse public fixtures in the
tests; no new platform-proven Coverage baseline is claimed in this receipt.
