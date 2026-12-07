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
