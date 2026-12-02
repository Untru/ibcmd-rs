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
