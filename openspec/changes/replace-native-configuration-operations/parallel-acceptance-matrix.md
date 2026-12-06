# Acceptance inventory and parallel integration — #817

This is the working inventory for the complete native-free objective, not
a new reduced acceptance contract. [`tasks.md`](tasks.md), the issue and
the specifications remain authoritative. A family is not complete merely
because one of its reference types, its first publication, or its managed
form was supported. Do not count a valid refusal as a completed operation.

## Inventory and evidence boundary

The checked-in public fixture pin `0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`
was inspected on 2026-12-05 from the two combined `Configuration.xml`
direct `ChildObjects` collections. Their actual coverage is 48 kinds and
1,089 root objects on 8.3.27.2214, and 49 kinds and 1,522 root objects on
8.5.1.1529. The schema-owned root XML order is in
`crates/ibcmd-schema/src/configuration_root.rs`; PaletteColor is present
only in the latter fixture. The numbers count root objects, not all nested
metadata or all valid variants.

The earlier [combined first-publication matrix](../../../docs/apply/evidence/native-free-coverage-first-publication-20261203.md)
proved 12/12 own XML/CF ingress/backend/profile cases at its own older sealed
fixture pin. That is historical evidence, not a proof against the current
fixture or every retained-data transition. For the final candidate, re-run
the complete current combined fixture on both exact builds and all three
storage routes. Use existing minimized fixtures for intermediate changes.

| Root kind | 27 count | 1529 count | Remaining acceptance direction (beyond prior subset proof) |
|---|---:|---:|---|
| Language | 2 | 2 | composition, default-language and reference effects |
| Subsystem | 9 | 10 | retained nested hierarchy, members, command/interface assets |
| StyleItem | 6 | 8 | membership, dependency/order and retained value changes |
| Style | 2 | 2 | body variants, composition and inverse |
| CommonPicture | 3 | 3 | payload variants, composition and inverse |
| Interface | 2 | 2 | retained layout/commands/assets and reference effects |
| SessionParameter | 1 | 1 | retained type, properties and dependency composition |
| Role | 5 | 5 | assigned-user SQL, Rights membership, changed default/assignment scopes |
| CommonTemplate | 162 | 170 | all body/resource variants, composition and inverse |
| FilterCriterion | 2 | 2 | retained types, content and dependencies |
| CommonModule | 12 | 12 | composed module body/flags, optional body/member changes |
| CommonAttribute | 12 | 12 | applicability changes, typed physical field/index migration |
| ExchangePlan | 12 | 14 | retained own fields, table parts, distributed/runtime registration |
| XDTOPackage | 1 | 1 | retained package/resource links, dependent types |
| WebService | 1 | 1 | retained operations/member and module lifecycle |
| HTTPService | 5 | 5 | retained templates, methods and module lifecycle |
| WSReference | 1 | 1 | retained definition and resource/reference lifecycle |
| WebSocketClient | 5 | 5 | retained runtime/registry binding, body and membership transitions |
| EventSubscription | 12 | 12 | mixed retained source/handler/membership and source references |
| ScheduledJob | 9 | 9 | remaining runtime-instance and composition variants |
| SettingsStorage | 1 | 1 | retained scope, generated service and runtime changes |
| FunctionalOption | 3 | 3 | composed storage/content/inverse cases beyond verified cohorts |
| FunctionalOptionsParameter | 1 | 1 | retained parameters and typed scope changes |
| DefinedType | 4 | 4 | live dependent-field expansion/type migration |
| Bot | 2 | 2 | retained queue schema/runtime and references |
| PaletteColor | 0 | 1 | 1529 retained membership, body/use and mixed changes |
| CommonCommand | 16 | 16 | retained commands, module bodies and reference composition |
| CommandGroup | 6 | 6 | retained group and command-reference composition |
| Constant | 14 | 14 | populated value/type and reference migration, singleton lifecycle |
| CommonForm | 513 | 919 | remaining layouts/managed and ordinary asset variants |
| Catalog | 74 | 79 | populated owned fields, sections, common attributes, indexes and structure |
| Document | 30 | 32 | populated owned fields, sections, numbering, register effects |
| DocumentNumerator | 5 | 5 | retained numbering and referenced Document semantics |
| Sequence | 1 | 1 | populated recorder/dimension/boundary migration |
| DocumentJournal | 5 | 6 | retained document map, column/index/schema and real records |
| Enum | 6 | 7 | composed membership/remapping with other owner/register types |
| Report | 7 | 8 | retained member/owned form/template/module and DCS composition |
| DataProcessor | 5 | 6 | retained member/owned form/template/module composition |
| InformationRegister | 28 | 28 | populated fields, dimensions/key and slice migration |
| AccumulationRegister | 5 | 6 | populated movement, totals/option and index/splitting variants |
| ChartOfCharacteristicTypes | 16 | 16 | retained fields, type/reference/hierarchy and member migration |
| ChartOfAccounts | 16 | 16 | retained fields, flags, subaccount/member and index migration |
| AccountingRegister | 6 | 7 | populated movement, subaccount/totals and dependency migrations |
| ChartOfCalculationTypes | 12 | 12 | retained fields, action-period/displacement and member migration |
| CalculationRegister | 4 | 4 | populated fields, base-period/recalculation and recorder migration |
| BusinessProcess | 17 | 17 | retained fields, route point and coupled Task migrations |
| Task | 14 | 14 | retained fields and coupled Process/addressing migrations |
| ExternalDataSource | 13 | 13 | nested tables/cubes/dimensions/fields, forms and exact-build routes |
| IntegrationService | 1 | 1 | retained channel/owner/settings/message relations and lifecycle |

The inventory is a scope checklist, not an exhaustive list of all nested
types or a claim that every listed variant is presently unsupported. Check
existing evidence first, then create a minimal positive and negative case
for a genuine gap. Do not duplicate measured tests just to inflate counts.

## Independent implementation tracks

| Track | Primary acceptance | Existing evidence to reuse |
|---|---|---|
| Role/security | Actual synthetic assigned-user Rights, membership/default and legitimate assignment transitions; preserve security and nonservice data; refuse inconsistent/corrupt state before mutation | [Role lifecycle](evidence/existing-role-lifecycle-publication-20261204.md), [assigned Rights](evidence/retained-role-assigned-rights-20261205.md) |
| Structural/reference owners | Typed physical/metadata/cache plan; additions, removals, type/shape/member changes with rows, exact recovery and inverse across actual owners; registers and table parts | [Reference target matrix](evidence/retained-direct-reference-families-20261205.md), [owner additions](evidence/retained-reference-owner-fields-20261205.md), [retirement design](design-retained-field-retirement.md), [Enum reduction](evidence/existing-enum-reduction-mssql-20261205.md) |
| Command/extension/recovery | Remaining native-free command routes and exact-build interruption/recovery/extension acceptance, without inventing unsigned artifacts or modifying licensing/authentication policies | [Dependency audit](../../../docs/apply/native-dependency-audit.md), [repair](evidence/native-config-repair-20261203.md), [extension design](design-extension-create.md), [extension update](design-extension-update.md) |
| Integration/service/resources | Complete descriptor-only/asset/runtime composition, size/locale/HelpSearch gaps, current Coverage and representative typical configurations; mandatory checks and reviewer evidence | [Registry SQL](evidence/own-retained-registry-sql-preflight-20261204.md), [owned templates](evidence/retained-resource-body-lifecycle-20261204.md), [managed forms](evidence/expanded-owned-form-sql-matrix-preflight-20261204.md), [initial combined](../../../docs/apply/evidence/native-free-coverage-first-publication-20261203.md) |

The command and storage/resource acceptance also includes all open
non-family items in the existing tasks and dependency audit. Completion of
the table alone cannot close #817.

## How to integrate efficiently without weakening verification

1. Work in separate owned worktrees derived from the same checkpoint; do
   not run two Cargo processes against the same target. Keep source checkout
   and logs small; read the single pinned public fixture without copying its
   full tree. Establish a unique disposable target/DB namespace and budget
   before each actual run, keeping laboratory databases and evidence on F.
2. Use failing-first narrow tests, schema-owned typed semantics, and
   `cargo xtask affected` / the relevant package and route test suites.
   Review each logical increment against the code and evidence, not the
   worker's summary. Interleave independent work, not competing changes to
   one backend or duplicated heavyweight builds.
3. Integrate related changes into a sealed candidate. Record its exact
   commit, binary SHA-256, clean build-info, fixture pin, commands and unique
   result manifests. Run each targeted affected backend/profile row once on
   that candidate (or again only after a relevant change). Keep the prior
   negative result if it determines the fix. Zero native candidate calls.
4. Use a small composed fixture for each relevant owner/family group. In a
   single owned lifecycle verify initial/source import, populated edit,
   canonical export/identity, repeat and actual recovery; compare data,
   schema, indexes and service state. Prove legitimate mixed changes as
   well as single-family operations and failure atomicity.
5. Immediately after each run, remove owned disposable bases, backups,
   temporary sources and unused caches including on failure. Record exact
   path/name, bytes, disposition, absence and free space before/after. Hold
   a build cache only for its imminent declared reuse, then clean it. Do
   not bypass a blocked cleanup or start the next heavy cycle until the
   cleanup barrier is satisfied. Preserve only compact evidence and fixed
   immutable references.
6. On the integrated candidate run both profile × three storage routes on
   current combined Coverage, both ingress methods, supported variations
   and representative BSP/ERP. Finalize full required `cargo xtask ci`,
   repository check jobs and independent review. Leave all unrelated
   mandatory gates and historical baselines unchanged. Do not close any
   parent requirement until every listed acceptance item has actual proof.

## Recording each case result

Each completed receipt must identify `(family or command, operation,
backend, exact runtime, populated/empty/mixed preimage, fixture pin,
sealed build, success/refusal expectation, source/identity comparison,
physical comparison, repeat, recovery, cleanup)`. A known refusal on a
valid case stays open. A negative corruption control proves a refusal
invariant only. A planned, uncompiled or older-commit test is not a green
result for the current candidate.
