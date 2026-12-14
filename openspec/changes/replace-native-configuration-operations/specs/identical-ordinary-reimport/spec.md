## ADDED Requirements

### Requirement: Complete identical ordinary reimport
The File and PostgreSQL publishers SHALL admit a full ordinary staged
configuration with the active nonzero generation only after proving exact
physical identity except for storage clocks. The stage SHALL carry one
explicit empty deletion marker. A generation match SHALL NOT authorize
any content, registration, schema, extension or dynamic change.

#### Scenario: Reload a direct export
- **GIVEN** an idle applied ordinary configuration
- **WHEN** a complete reimport stages the same parts, names, attributes,
  sizes and bytes with refreshed clocks and an empty deletion list
- **THEN** atomic apply consumes the stage and preserves the configuration
  generation, application records, schema and ordinary metadata
- **AND** another apply without an intervening import performs no writes

#### Scenario: Reused generation hides a change
- **WHEN** any ordinary part is missing, added, renamed or changed or the
  deletion list is absent, invalid or nonempty
- **THEN** publication refuses before mutation and retains the staged input

### Requirement: SQL Server ordinary service refresh

SQL Server 8.5.1.1529 SHALL admit a distinct-generation ordinary reimport
with only the three standard service rows when both root and platform
version are unchanged and only the generation and all three service
identities are renewed. No content or physical schema change is implied.

#### Scenario: Refresh the applied ordinary configuration
- **WHEN** a held, registration-free snapshot has the exact sparse refresh
- **THEN** the ordinary SQL transaction publishes its service rows and
  clears the stage with the same recovery and postimage checks

#### Scenario: Reject an unclassified version change
- **WHEN** the stage lacks a service, changes a non-service identity,
  adds unrelated data or changes physical attributes
- **THEN** the service refresh route refuses before publication

### Requirement: Typed validation of retained bodies
A full identical reimport SHALL keep the ordinary descriptor, body and
template version checks even when all stored bytes are equal.

#### Scenario: Retained scalar template is damaged
- **WHEN** both active and staged copies carry the same invalid template
- **THEN** apply refuses without changing the database, backup or stage

#### Scenario: Reimport the two uncounted entries of an ordinary CF
- **GIVEN** the exact converted inventory with zero root and version
  stamps, a fresh versions stamp, and exactly two unversioned content
  entries for a declared CommonTemplate and its body
- **WHEN** a complete identical File or PostgreSQL stage retains every
  physical part, its generation and the explicit empty deletion marker
- **THEN** the planner SHALL validate the typed descriptor and complete
  stored body before preserving both zero stamps
- **AND** single or unrelated placeholders, damaged bodies and changed
  generations SHALL NOT receive this copy admission

#### Scenario: Preserve a verified native map with a counted prefix
- **GIVEN** a complete identical stage whose native version map counts only
  a prefix and whose full inventory matches every physical row
- **WHEN** the two zero content stamps identify a CommonModule and its body
- **THEN** ordinary reimport SHALL preserve the verified native map
- **AND** a CommonTemplate pair in such a map SHALL fail the exact converted
  inventory requirement before publication

#### Scenario: Refresh service stamps from an imported CF archive
- **GIVEN** a complete active map with the CF converter's zero root and
  version identities and a populated versions identity
- **WHEN** the ordinary service stage supplies a new generation and three
  distinct fresh nonzero identities without changing content
- **THEN** publish the refresh, refusing a single zero placeholder,
  a zero versions identity or any reused service stamp

### Requirement: Exactly scoped SQL Server 8.3.27.2342 service reimport

After a first publication on SQL Server 8.3.27.2342 the engine SHALL
admit the exact three-row service refresh under the existing portable
snapshot and postimage guards. It SHALL reject edits, additions or removals
of metadata, modules, templates and ordinary rows via this capability.

#### Scenario: Reimport an unchanged dump

- **GIVEN** an initialized ordinary generation on verified 8.3.27.2342 storage
- **WHEN** the root and version are byte-identical and only service identities in the version map are renewed
- **THEN** publication commits the service rows and consumes the stage without any schema mutation
- **AND** the profile still rejects ordinary module edits and unrestricted existing-generation publication.

### Requirement: Preserve ordinary exchange plans during exact service refresh

For an unchanged non-distributed exchange plan on SQL Server 8.3.27.2342
or 8.5.1.1529 the implementation SHALL verify that DBNames has no distributed
register and both registration relations are absent. Service refresh SHALL
require the same strict version map and inventory checks as a distributed
refresh and SHALL NOT create registration tables.

#### Scenario: Registration inventory contradicts exchange plan descriptors
- **WHEN** a service-only refresh encounters missing or unrelated node identities or a distributed flag inconsistent with the registration inventory
- **THEN** reject the refresh before rendering SQL, even when both physical registration tables are absent

#### Scenario: Refresh service rows without distributed registration
- **WHEN** an ordinary exchange plan is present and only the three service identities and generation change
- **THEN** verify absence of both relations before planning and on both sides of the held publication
- **AND** refuse when a physical relation appears, extension books are present, or any non-service data changes

### Requirement: Keep empty distributed registration unchanged on a service refresh

A SQL Server 8.3.27.2342 or 8.5.1.1529 service refresh for an unchanged distributed
configuration SHALL prove the staged service-only transition and the
presence of both empty physical registration relations. It SHALL hold
the empty preimage through commit and recheck it after publishing.

#### Scenario: Staged services with a distributed exchange plan

- **WHEN** the stage only renews service identities and the current configuration has a distributed node
- **THEN** an empty pair of ordinary user registration tables permits service publication without registration DML
- **AND** missing tables, pending changes, extension properties, or a non-service stage stop publication.
