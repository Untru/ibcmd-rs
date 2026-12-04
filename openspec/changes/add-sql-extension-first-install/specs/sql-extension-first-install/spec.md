## ADDED Requirements

### Requirement: New extension identity shall be verified before first installation

The SQL first-install path SHALL distinguish a new extension from an update of
an active extension. It SHALL reject duplicate names/identities, ambiguous
registry inventory, unknown exact platform or unproven lifecycle facts before
writing SQL or creating any activation stage.

#### Scenario: Non-colliding identity at preflight

- **GIVEN** a validated extension proposal and a complete idle registry inventory
- **WHEN** the proposed identity is not registered and its name is not used
- **THEN** preflight returns a new-install candidate without changing the database

#### Scenario: Duplicate or ambiguous registration

- **GIVEN** an existing extension with the proposed identity or name
- **WHEN** first installation is requested
- **THEN** the operation refuses before any CAS or registry writes

### Requirement: First-install diagnostics shall be read-only

The `mssql-extension-first-install-check` command SHALL validate the complete
CFE graph or compile and compare the source tree, and optionally observe the
live registry through the authorized read-only client. The diagnostic SHALL
distinguish independently observed build/schema fingerprints from verified
physical database binding, and an unlocked visible-row census from a locked
preimage with verified full registry visibility.
It SHALL NOT stage or publish the extension or report publication readiness.

#### Scenario: Offline CFE graph check without original source

- **GIVEN** a standalone CFE and no source tree
- **WHEN** the diagnostic validates the graph against an exact profile
- **THEN** it reports graph compatibility separately from strict source proof and publication support

#### Scenario: Live census and proposed identity check

- **GIVEN** an exact-build target, authorized read-only registry access, verified source and a proposed registry identity
- **WHEN** the diagnostic observes visible registry rows and validates identity collisions within that observation
- **THEN** it reports the visible census without claiming complete visibility, idle generations, locked preimage or publication readiness

### Requirement: Exact-build first publication shall be atomic and complete

The first-install executor SHALL use an evidenced exact SQL platform/storage
profile, complete typed descriptor and CAS manifest graph, and a validated
registry/service preimage. It SHALL refuse unknown required fields rather than
infer opaque or license-associated state. It SHALL publish the entire verified
new extension and registry state together, or leave every row unchanged.

#### Scenario: First installation without native source tools

- **GIVEN** a disposable SQL infobase and an admitted exact profile
- **WHEN** ibcmd-rs creates, loads, and applies a new extension source tree
- **THEN** ibcmd-rs lists and strictly exports the active extension without native CLI calls
- **AND** the exported source equals the retained oracle for that extension

#### Scenario: Failure or unsupported profile

- **GIVEN** a missing lifecycle fact or mismatched preimage
- **WHEN** the first-install pipeline is requested
- **THEN** it refuses without leaving CAS, registry or structural changes

### Requirement: First-installed extension shall support subsequent additive migration

An admitted first-installed extension SHALL be eligible for the existing
guarded extension restructure path, preserving data and references across an
additive update.

#### Scenario: Add catalog, register and document field

- **GIVEN** installed CovCombined 1.2.0.7 with control records and references
- **WHEN** ibcmd-rs loads and applies 1.2.0.8 adding the three structures
- **THEN** preexisting record IDs, values and references survive unchanged
- **AND** new structures accept records and repeated apply is a no-op
