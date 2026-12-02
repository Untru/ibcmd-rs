## ADDED Requirements

### Requirement: File structural publication consumes the complete shared plan

The File backend SHALL obtain structural facts from the descriptor holding the
publication lock, bind them to the complete physical and configuration source,
and consume every represented typed physical operation and all shared service
and schema postconditions in one verified atomic generation. It SHALL NOT
interpret SQL expressions or invoke a platform executable.

#### Scenario: A populated existing catalog changes its stored structure

- **GIVEN** an authentic applied configuration and a stage admitted by the shared S1 planner
- **WHEN** File apply executes its complete typed rebuild plan
- **THEN** copied application values survive and generated values follow the measured File protocol
- **AND** CONFIG, the consumed stage, PARAMS, FILES, DBSchema and SchemaStorage publish with every application mutation once
- **AND** the backup is the exact complete pre-publication file and repeat apply is read only

#### Scenario: Physical facts cannot be assumed from empty defaults

- **WHEN** the backend reads predefined data, extension registries or extension schema state
- **THEN** actual records and schema-owned field definitions are inspected under the same descriptor
- **AND** unresolved registered, orphan or prepared extension state remains a precise shared admission refusal
- **AND** application nodes and registration records retain their existing admission

#### Scenario: No structural operation may be silently left unconsumed

- **WHEN** a plan carries an unsupported method, a missing physical table operation or an unmeasured generated-version batch
- **THEN** File apply refuses before publication
- **AND** no empty bootstrap, fabricated physical facts or partial service update substitutes for the required transition

#### Scenario: A stale or failed structural publication preserves recovery

- **WHEN** source identity, source records, schema, index integrity or a later mutation fails validation
- **THEN** the source and previous backup remain unchanged
- **AND** no mixed configuration, schema and application generation becomes visible
