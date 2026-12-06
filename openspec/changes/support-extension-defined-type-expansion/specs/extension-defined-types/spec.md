## ADDED Requirements

### Requirement: Safely apply evidenced additive type expansions

The extension updater SHALL apply an additive reference member to an adopted defined type only when it can prove the effective type identities, every dependent storage layout and all necessary schema and cache updates for the platform version.

#### Scenario: Supported composite reference expansion

- **GIVEN** an evidenced additive reference expansion with all dependent layouts and caches understood
- **WHEN** the extension is applied to a disposable infobase
- **THEN** existing values and identities are preserved and the added type is usable after activation

### Requirement: Refuse unmodeled transitions before publication

The updater SHALL reject an ambiguous, destructive or unmodeled defined-type transition before staging or publishing any changes.

#### Scenario: An unknown dependent storage layout

- **GIVEN** a defined type used by a stored field whose effective layout is not supported
- **WHEN** the extension update is requested
- **THEN** the updater reports the unsupported transition and leaves the database unchanged

### Requirement: Detect concurrent modifications

The updater SHALL verify the relevant database state has not changed between planning and transactional publication.

#### Scenario: A dependency changes during planning

- **GIVEN** a planned defined-type expansion
- **WHEN** a relevant schema or metadata record changes before publication
- **THEN** the update fails without publishing a partial transition
