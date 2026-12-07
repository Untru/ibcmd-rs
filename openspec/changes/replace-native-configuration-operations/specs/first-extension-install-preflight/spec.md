## ADDED Requirements

### Requirement: First local extension preflight is not publication

The own first-install diagnostic SHALL validate complete extension package and
candidate identity separately from actual registration and activation, and
SHALL refuse publication without independently established lifecycle facts.

#### Scenario: Complete candidate on an exact measured profile

- **GIVEN** an ordinary complete CFE with a strict graph and matching outer Configuration identity
- **WHEN** the first-install preflight validates the candidate, optionally against supplied source and captured existing registry
- **THEN** the diagnostic reports graph and source/registry evidence distinctly and reports the unadmitted publication lifecycle without modifying any database

#### Scenario: Invalid or unobserved candidate preimage

- **GIVEN** a missing or aliased graph row, wrong outer UUID, unmeasured profile, non-idle or incomplete registry, or colliding identity
- **WHEN** the corresponding first-install evidence is checked
- **THEN** validation refuses and creates no registration, prepared rows, opaque or unrelated state

### Requirement: Fresh extension physical namespace observes all retained mappings

Fresh DBNames allocation for the existing registered-extension transition SHALL
bind the complete main, system and neighboring ledgers before allocation.

#### Scenario: Allocate above retained high-water marks

- **GIVEN** exact complete DBNames ledgers and a new owned-identity request
- **WHEN** the fresh physical namespace is planned
- **THEN** every retained mapping remains unchanged and the new numbers follow the existing checked shared counter/reservation rule

#### Scenario: Unclassified or reused identity

- **GIVEN** a malformed, incomplete, ambiguous, underreported or colliding physical namespace census
- **WHEN** fresh namespace planning is requested
- **THEN** the planner refuses before any structural or service publication

The retained ledger checks SHALL use canonical UUID identities and unique
physical kind/number mappings within each ledger. A real identity can have
multiple distinct kinds, while nil is an anonymous service identity and
cannot be requested for a new allocation. A neighboring ledger SHALL have a
canonical nonnil extension UUID suffix or the measured shared `DBNames-Ext-1`
name; arbitrary ledger names SHALL NOT be admitted.

### Requirement: Initial extension reference context is bound to the active main configuration

When both a main reference source and a target are supplied to first-install
preflight, the diagnostic SHALL capture the complete ordinary active main
configuration under the same read-only snapshot as registry evidence. Its
strict source rendering SHALL match the sealed main XML and asset bytes and
paths, except `ConfigDumpInfo.xml`, which does not enter extension authoring.
This observation does not establish future write custody or publication.
MSSQL diagnostic connections SHALL use the own reader's normal certificate
validation by default; a deliberate `--trust-server-certificate` diagnostic
argument SHALL be passed only for an explicitly selected MSSQL target.

#### Scenario: Matching main reference source

- **GIVEN** a settled ordinary target on either admitted source dialect and its complete main source tree
- **WHEN** first-install preflight checks an extension against the supplied reference source and target
- **THEN** it reports the verified main source binding and continues to report publication unsupported without modifying the database

#### Scenario: Stale, incomplete or unclassified main reference source

- **GIVEN** an uninitialized or unclassified target, prepared main configuration, mismatched source dialect, or a missing, extra or changed source file
- **WHEN** preflight attempts to bind the supplied main source
- **THEN** it refuses the diagnostic without registration, stage or application writes
