## ADDED Requirements

### Requirement: Native-free main configuration generation identity

`infobase config generation-id` SHALL read the effective main configuration's
generation identity on File, PostgreSQL and MSSQL using their own row readers.
When a completed stage is selected by the ordinary main-configuration view,
the command SHALL report that stage's generation; otherwise it SHALL report
the current generation. A genuinely empty configuration SHALL have the nil
identity. The result SHALL use the same 40 lowercase hexadecimal characters
as the native command, with the UUID's little-endian field representation
followed by eight zero digits. The operation SHALL not publish or mutate
configuration data or start a platform process. Invalid effective inventory,
malformed effective versions and unfinished active operations SHALL be reported
instead of inventing an identity. An incomplete stage that does not qualify as
a completed effective view retains the ordinary export fallback to the active
configuration. Extension generation identity is a separate route.

#### Scenario: Before, during and after ordinary publication

- **GIVEN** a valid applied main configuration and a later complete staged edit
- **WHEN** generation-id is queried before staging, after staging and after apply
- **THEN** it reports the original identity, the staged identity and the same applied identity respectively

#### Scenario: An empty created database

- **GIVEN** an absent configuration in an otherwise valid created database
- **WHEN** generation-id is queried
- **THEN** it returns the native nil identity without changing the database
