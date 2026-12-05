## ADDED Requirements

### Requirement: Reuse the measured structural decision as a typed plan

The shared apply planner SHALL reuse the existing S1 classification, independent
descriptor cross-check and physical/schema/cache plan. It SHALL expose the
admitted typed plan before backend SQL rendering. File and PostgreSQL executors
SHALL consume typed operations and values, never translate SQL text. The
existing MSSQL decision and refusal behavior SHALL be preserved.

#### Scenario: A catalog gains a variable-length string attribute

- **WHEN** both existing decoders agree on the added attribute
- **THEN** the common decision returns its table, schema, names and cache changes
- **AND** the copied values retain explicit source table/column identities and the native empty-string default
- **AND** MSSQL can render the same decision through its existing adapter

#### Scenario: Another staged change is not covered by the plan

- **WHEN** classification or the remaining blockers identify an unexplained change
- **THEN** no typed structural plan is admitted for publication

### Requirement: Bind genuine backend facts and execute the entire plan

Structural publication SHALL bind actual predefined-data, extension and
registration facts from the locked backend, along with its physical preimage.
The executor SHALL apply the planned data, table, schema and service-cache
changes together and verify the complete result. Missing backend facts or an
unimplemented physical mutation SHALL fail before publication.

#### Scenario: The configuration fingerprint is unchanged but application state changes

- **WHEN** the physical source or facts used to plan migration no longer match
- **THEN** the executor refuses the stale plan without changing data or an earlier backup

#### Scenario: A backend has not implemented a native default

- **WHEN** a typed migration requires an unmeasured physical value or row-version transition
- **THEN** it is recorded as unfinished implementation and refused before writing
- **AND** the executor does not substitute another backend's SQL literal

### Requirement: Resolve direct reference additions from the measured graph

For a measured direct reference type added to an existing object, the planner
SHALL bind the generated reference type to the target descriptor, root
collection, native NamesTables entry, DBNames allocation and exact physical
schema. The same bound type SHALL determine both the field and the XDTO
property. Each backend SHALL preserve the current records and initialize the
new column with the native empty reference representation.

#### Scenario: A populated catalog gains a direct reference attribute

- **WHEN** its staged attribute type and target reference identity are present
  and consistent throughout the measured graph
- **THEN** the plan includes the correct typed reference field, XDTO property
  and backend-independent empty-reference default
- **AND** native-free execution on each represented backend preserves the
  original application values and exact preimage/recovery conditions

#### Scenario: A retained reference target belongs to another represented family

- **GIVEN** complete active and effective metadata graphs and a native-shaped reference binding for a retained document, enumeration, exchange plan, characteristic/account/calculation chart, business process or task
- **WHEN** an existing object's stage adds a direct reference attribute to that generated Ref identity
- **THEN** the common planner SHALL select the exact declared target table and reference type without specializing the physical executor by metadata family
- **AND** a legitimate multi-table owner SHALL have its main Ref and secondary generated table bindings distinguished and validated; ambiguous aliases, missing secondary identities and wrong categories SHALL refuse before publication
- **AND** the new field, XDTO property, empty values, preserved records and recovery SHALL be verified on all three backends and both selected profiles

#### Scenario: A sparse stage preserves the reference descriptor graph

- **GIVEN** ConfigSave contains only the changed descriptor rows, while unchanged root and reference-target descriptors remain in Config, including multipart descriptors
- **WHEN** the structural planner resolves a direct reference addition
- **THEN** it SHALL bind the staged file census and compose the complete effective descriptor graph from the contiguous stored parts and staged overlay
- **AND** missing or duplicate parts or an explicitly staged descriptor without its complete bytes SHALL refuse before publication

#### Scenario: Exact 8.5.1.1529 retained reference name allocation

- **GIVEN** a proved retained primary-reference table and direct-field ledger, and the explicit 1529 build's known global reusable-name policy
- **WHEN** a plain existing Catalog receives a bound direct reference attribute
- **THEN** the new Fld allocation SHALL use the same global policy as the measured string-field transition, preserving every existing allocation
- **AND** the known post-Consts chart reservations SHALL be distinguished from arbitrary header slack, which SHALL refuse together with stale or unbound physical allocations

#### Scenario: The reference graph is inconsistent

- **WHEN** a required type, target, table allocation or descriptor binding is
  missing, ambiguous, changed or not represented by the measured rules
- **THEN** publication SHALL refuse before any mutation rather than guessing
  a table or treating the reference type as a primitive type

#### Scenario: A structural edit retains ordinary ExchangePlan owners

- **GIVEN** the stage retains the exact non-distributed ExchangePlan descriptor census, and the locked DBNames, NamesTables, DBSchema and physical Node namespace agree with it while actual configuration-registration relations are absent
- **WHEN** a separately verified structural addition changes another object
- **THEN** the planner SHALL preserve every Node relation and its records while publishing the typed addition
- **AND** an unproved Node owner, changed ExchangePlan, distributed plan or present configuration-registration relation SHALL require its own transition rather than treating registration as absent

### Requirement: Retained reference owners publish their own new direct fields

The structural planner SHALL bind each changed owner to its actual declared
metadata family, stored field layout and complete retained descriptor graph.
It SHALL reuse the typed data copy, derived caches and exact-build name
allocation independently of the storage backend.

#### Scenario: A Document and ordinary ExchangePlan gain own reference fields

- **GIVEN** both owners have actual application records and the retained ExchangePlan is non-distributed with an exact registration-free Node namespace
- **WHEN** one own-only stage adds unindexed direct reference attributes to their main tables without changing the other descriptor properties or member collections
- **THEN** the plan SHALL publish the new fields and their typed empty values, preserving every existing non-version value, unrelated relation and retained allocation
- **AND** the XDTO properties and registry member identities SHALL agree with the staged source; the source, repeat and recovery SHALL be verified on all three backends and both exact profiles

#### Scenario: A reference-owner structural preimage does not agree

- **WHEN** the owner has a changed registration identity, distributed registration, an unproved field allocation, an inconsistent descriptor or another unrepresented structural change
- **THEN** the backend SHALL refuse before publication without replacing the staged preimage or the previous recovery state

### Requirement: Retained physical reference-owner membership shares the structural model

The engine SHALL use the retained own-field membership plan for represented characteristic,
account and calculation charts, business processes and tasks. It SHALL bind the original
physical schema, standard companion relations, member identities and process/task dependency
graph before accepting a change. The generic copy/recovery plan SHALL preserve all unrelated
fields, rows and indexes.

#### Scenario: Retained physical reference-owner adds or removes a direct field

- **WHEN** a represented retained owner changes only its unindexed own Attribute membership
- **THEN** the planner derives its original table from the shared typed family projection and
  publishes the exact changed field, registry and XDTO with the common data-preserving plan

#### Scenario: The declared owner shape or companion graph is inconsistent

- **WHEN** retained member order, unrelated descriptor state, standard relation, generated type
  or process/task inverse graph differs, or an unsupported physical member is present
- **THEN** the planner refuses before publication and leaves the base unchanged

### Requirement: Retained independent information registers publish own Attribute membership

An independent nonperiodic InformationRegister with no history, totals,
unrepresented member collections, master dimensions or separately indexed
members SHALL use the shared typed rebuild for its own unindexed Attribute
membership. Its complete root and generated-type graph, nil-type NamesTables
owner binding, DBNames allocations, registry records and XDTO family SHALL
be bound to the declared metadata. The register's dimension key and resource
fields SHALL be retained without any descriptor or storage change.

#### Scenario: An ordinary retained information register acquires or loses own Attributes

- **GIVEN** the locked ordinary register table has the complete typed old dimension, resource and Attribute census, and exact physical key and indexes
- **WHEN** the stage changes only the register's own unindexed Attribute membership and the exact deletion census agrees
- **THEN** publication SHALL use the verified old and target table definitions, preserve every dimension, resource and surviving Attribute value and allocation, give newly added fields their typed empty values, and retire only the declared removed fields
- **AND** the registry's complete owner/member census and the exact Record, RecordSet and RecordKey XDTO block SHALL agree with the staged descriptor; repeat and recovery SHALL preserve the verified preimage on each backend and supported profile

#### Scenario: Exact 1529 register allocation starts from a complete live ledger

- **GIVEN** a register-target membership edit on the explicit 1529 profile and a complete conflict-free ledger of active represented ordinary register and reference-owner allocations, with no historical retired Fld entries
- **WHEN** the planner binds the new or removed unindexed string or direct-reference field
- **THEN** it SHALL allocate within the proved global ledger and preserve retired names at the removal boundary
- **AND** any already retired Fld entry SHALL refuse until the register-specific subsequent historical lifetime is established; an unrelated direct-owner edit SHALL retain its prior reference-ledger admission, and 27 append-only admission SHALL remain unchanged

#### Scenario: An information register preimage exceeds the represented ordinary scope

- **WHEN** periodicity, subordinate recording, data history, totals, a master or indexed member, a separate form/command/template collection, an unrepresented common-attribute scope, a changed dimension/resource or surviving-Attribute descriptor, an invalid ledger or source key differs from the supported transition
- **THEN** publication SHALL refuse before mutating the database or replacing its previous recovery image

### Requirement: Retire retained own fields without prematurely recycling names

The typed structural planner SHALL distinguish removal of a live field from
cleanup of a previously retired name. The exact-build name policy SHALL
use the proved complete active metadata/physical census and preserve all
unrelated identities, data and caches across the transition.

#### Scenario: A populated retained Document or ordinary ExchangePlan loses an own field

- **GIVEN** the retained owner and its original field identity are bound to the complete descriptors, physical schema, name ledger and derived caches, and any ExchangePlan owner has the proved registration-free Node namespace
- **WHEN** the own-field membership is reduced with a matching staged deletion and no unrelated owner or member changes
- **THEN** the common plan SHALL remove that physical column and its member cache entries, preserving all other fields, records, indexes and owner identities
- **AND** the removal publication SHALL retain the field's historical name allocation according to the measured profile, with exact source, no-op repeat and recoverable preimage on all three storage backends

#### Scenario: Exact 1529 allocates before cleaning earlier retired names

- **GIVEN** an explicit 8.5.1.1529 ordinary retained-field stage and a complete conflict-free ledger containing a previously retired Fld entry, with neither an active metadata identity nor a physical field using it
- **WHEN** the measured subsequent own-field addition allocates its number
- **THEN** the planner SHALL treat every preexisting entry as occupied during allocation, including the earlier retired entry
- **AND** only after allocation SHALL it remove the eligible earlier retired entry from the published ledger, leaving new retirements, unrelated entries and the applicable allocation header intact
- **AND** a subsequent stage may reuse that now-free number with the new field's correct default, while the 27 append-only profile continues to allocate above its header

#### Scenario: Retirement conflicts with a live allocation

- **WHEN** a purported retired name instead binds to an active descriptor, existing field, conflicting physical position or unmatched deleted-list identity, or the census is incomplete
- **THEN** the planner SHALL refuse before publication, without making that number available or changing the staged image or existing recovery state

### Requirement: Retained independent information register attribute membership

The planner SHALL admit only the typed unindexed own Attribute membership
transition of a nonperiodical independent InformationRegister with a complete
unchanged dimension/resource, recorder, generated-identity and stored-schema
preimage. It SHALL preserve the existing RecordKey, RecordSet, keys and values
and update the Record XDTO and registry member using the shared typed copy and
publication mechanism. Exact-build allocation SHALL require a fully bound
ledger and independently evidenced native lifetime policy for any historical
name reuse.

#### Scenario: Own attribute membership changes in a populated register

- **GIVEN** an ordinary independent nonperiodical register with persisted rows and an exact dimension/resource, name, registry and physical table preimage
- **WHEN** an unindexed direct own Attribute enters or leaves the descriptor, with an exact staged deleted census for retirement
- **THEN** the common structural plan SHALL preserve the dimension keys and all retained values, produce the typed empty value of an added field or remove precisely the retired field, and publish the corresponding Record and registry membership

#### Scenario: Register membership or a dependency is inconsistent

- **WHEN** the stage changes the dimension/resource layout, recorder domain, slices, an index or another unsupported member, or the held ledger, table or cache preimage differs
- **THEN** publication SHALL be refused without altering the database, staging or recovery preimage

### Requirement: Defined type expansion has no invented nesting ceiling

The common typed pattern lowerer SHALL traverse declared defined-type
references without an implementation-selected depth limit. It SHALL preserve
type item order and multiplicity, reject a cyclic dependency explicitly and
report fallible resource/allocation or representation failure before issuing
an incomplete plan. Unrepresented type syntax is not admitted by this rule.

#### Scenario: Nested and shared defined types

- **GIVEN** an acyclic defined-type graph containing more than eight declared reference edges and shared descendants
- **WHEN** the common lowerer expands that measured pattern grammar
- **THEN** it SHALL return the complete ordered expansion, including repeated occurrences
- **AND** a cyclic path SHALL be refused rather than recursively growing or emitting a partial pattern.

### Requirement: Generate the measured initial descriptor-only type caches

For an admitted initial DefinedType, SettingsStorage or WSReference descriptor,
the initial planner SHALL bind the complete descriptor through the common
closed source context and verify its generated type identities. It SHALL
include that owner's native registry record, the category-specific generated
TypeIndex entry and, for a DefinedType, its declared TypeSets pattern in native
collection order. An unrepresented auxiliary asset, owned child, incompatible
generated category or ambiguous type/value identity SHALL be refused before
publication.

#### Scenario: Catalog dependencies and mixed generated-type roots

- **GIVEN** the measured 8.3.27 and 8.5.1 initial cohort of four DefinedType variants, SettingsStorage and WSReference with its catalog dependencies
- **WHEN** the staged configuration is first applied
- **THEN** its registry, TypeIndex and TypeSets SHALL match the native reference
- **AND** each unchanged cache, the database schema, DBNames and initial data SHALL retain its independently planned contents.

#### Scenario: A standalone generated type owner with no application tables

- **GIVEN** an initial DefinedType-only or SettingsStorage-only configuration on either measured platform
- **WHEN** the planner publishes its generated caches
- **THEN** the native singleton constants name SHALL be reserved once in DBNames without introducing a physical table
- **AND** a WSReference-only configuration SHALL retain the original DBNames allocation counter.

### Requirement: Bind initial command and filter caches to verified metadata

For each admitted initial CommandGroup, CommonCommand, FilterCriterion or
ExternalDataSource descriptor envelope, the planner SHALL derive cache
entries from its verified complete descriptor and closed configuration
ownership graph. It SHALL retain the exact measured cache ordering,
identities and service/physical consequences, with no application-name
special case. An unrepresented child, auxiliary row or unresolved dependency
SHALL refuse before publishing any operation.

#### Scenario: Independent groups, commands, filters and external-source cases

- **GIVEN** separately measured first-apply inputs of these families and fixed auxiliary control on each supported platform profile
- **WHEN** an envelope has a complete implemented typed planner
- **THEN** all sixteen SI rows, native names and physical schema consequences SHALL match that case's independent native reference
- **AND** the same typed output SHALL be consumed by each supported backend without invoking a native process.

#### Scenario: Initial filter criteria with represented physical member content

- **GIVEN** closed initial descriptors for filter criteria and their referenced catalog/document attributes including tabular attributes
- **WHEN** the planner binds those members to their verified owners and compatible type patterns
- **THEN** filter membership and owner/member mappings SHALL follow the measured native order and preserve each actual member pattern
- **AND** the initial physical plan SHALL allocate and declare the measured additional indexes once per member while preserving explicit metadata indexes
- **AND** an unresolved, ambiguous or incompatible member SHALL refuse before publishing any operation.
