## ADDED Requirements

### Requirement: Native-free recovery of configuration publication

`infobase config repair` SHALL resolve the selected main infobase's persisted
configuration and schema state on File, PostgreSQL and MSSQL, under the same
exclusive snapshot/transaction that owns any recovery mutation, without
invoking the installed platform. The default, `--commit`, `--rollback` and
`--fix-metadata` modes SHALL obey the measured native state machine. A settled
state SHALL be a no-op; it SHALL not apply or discard a completed preparation.
Malformed service protocols or unclassified recovery state SHALL be refused
before a write. On an interrupted publication the recoverer SHALL classify the
actual configuration service markers, `SchemaStorage`, declared pending
definitions, physical relations and data. It SHALL restore the appropriate
proven generation, preserve all unrelated data, and verify the recovered
postimage before committing. Recovery of an externally interrupted native
operation is distinct from recovery of this tool's own atomic publication.

#### Scenario: Settled schema with valid or invalid application metadata

- **GIVEN** a settled current schema and no unfinished generation, including a complete staged configuration
- **WHEN** any repair mode is requested
- **THEN** repair keeps the configuration, stage, schema and data unchanged
- **AND** does not substitute a metadata syntax or graph check for repair

#### Scenario: Interrupted first publication before any old-structure removal

- **GIVEN** genuine native Config `.new` copies of the complete ConfigSave preparation, the old DBSchema and SchemaStorage status 200, and an exact newly created NG relation census with no old-generation removals
- **WHEN** the measured rollback-to-settled recovery is performed
- **THEN** the pending physical NG generation alone is removed and SchemaStorage returns to status 100 with its original current schema
- **AND** the preparation and all original rows are retained, with an atomic recovery proof
- **AND** subsequent native-free apply publishes the intended configuration

#### Scenario: Later interruption or unclassified marker

- **GIVEN** an interrupted data migration, old-generation deletion or rename, or an unrecognized recovery marker
- **WHEN** repair is requested
- **THEN** a proven native-equivalent recovery path is selected, or the operation refuses before changing the database if the state cannot yet be proved
- **AND** a refusal is not treated as a completed recovery route

#### Scenario: Rehearse own PostgreSQL continuation without publication

- **GIVEN** an admitted settled PostgreSQL main configuration preparation after repair
- **WHEN** `config apply --dynamic=disable --rehearse` is requested explicitly
- **THEN** the existing checked own publication transaction verifies the same physical postconditions and acknowledges ROLLBACK
- **AND** the original database state remains unchanged; the report distinguishes rehearsal from execution and retains the own recovery receipt
- **AND** unsupported backend, extension, dynamic mode or session-management combinations refuse before mutation
- **AND** missing rollback acknowledgement is a failure, not publication or successful rehearsal
