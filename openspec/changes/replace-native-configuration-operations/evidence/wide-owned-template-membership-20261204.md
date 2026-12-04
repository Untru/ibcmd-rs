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

The remaining native same-stage comparisons of the added child variants,
live SQL transactions, additional structural owner variants, combined
registration/security/runtime migrations and the rest of the command suite
remain open. The generated child variants reuse public fixtures in the
tests; no new platform-proven Coverage baseline is claimed in this receipt.
