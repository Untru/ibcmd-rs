## ADDED Requirements

### Requirement: Publish an existing ordinary module edit without platform executables

The File and PostgreSQL executors SHALL publish a complete existing main
configuration's ordinary module-only stage using the shared admission and
held backend context. They SHALL preserve every unmodified physical row,
configuration schema, service records and unrelated application records;
publish selected staged headers exactly; consume ConfigSave; and advance
the measured mobile-version ring where present. No platform executable
or unclassified structural, registration, extension or protected-module
operation is used.

#### Scenario: Existing ordinary module edit

- **GIVEN** an applied configuration with a complete settled schema and
  a complete stage changing only an existing ordinary module body
- **AND** the target platform is explicitly identified and the backend
  has verified its registration and physical context
- **WHEN** apply executes
- **THEN** it consumes the stage, preserves unrelated records and schema,
  and exports the edited source with the promoted generation
- **AND** a repeated empty-stage apply does not modify durable state.

#### Scenario: Unsupported or inconsistent source

- **GIVEN** a malformed or missing body, unclassified stage or active
  inventory, different metadata or asset membership, unresolved dynamic
  state, registration work, or stale physical context
- **WHEN** apply is requested
- **THEN** it refuses without publishing changes or replacing a File backup.

#### Scenario: Ordinary native counted-prefix inventory

- **GIVEN** an existing ordinary main configuration and module-only stage
  whose native database versions row declares the measured counted prefix
  and retains all complete named pairs
- **WHEN** both maps are bound to every held physical inventory, root
  descriptor and service version
- **THEN** the own apply consumes the stage and preserves the complete
  native map and unrelated physical rows
- **AND** invalid, unbound or dynamic maps and non-exact generated first
  publication inventories remain refused.

#### Scenario: Publication failure

- **GIVEN** an admitted stage and a guarded publication
- **WHEN** any precommit validation, receipt or storage write fails
- **THEN** File preserves the original file and backup, and PostgreSQL
  rolls back before commit; an uncertain commit is not a successful receipt.
