## ADDED Requirements

### Requirement: Bind File schema numbers to the allocation registry

File creation and first publication SHALL preserve a consistent mapping
between DBSchema, main SchemaStorage and DBNames. Existing File apply SHALL
validate the mapping before publishing either Catalog change.

#### Scenario: A fresh File base

- **GIVEN** a fresh Russian File base on 8.3.27.2214, 8.5.1.1150 or 8.5.1.1529
- **WHEN** the mapping is checked at creation and after first apply
- **THEN** each declared allocation resolves to its expected owner and number under the existing subtable rules

#### Scenario: A conflicting allocation in an existing base

- **GIVEN** a declared table number that conflicts with its DBNames entry
- **WHEN** File apply checks the pending Catalog change
- **THEN** it reports the table, declared number and registry number
- **AND** the database, pending stage and existing backup remain byte-for-byte unchanged

### Requirement: Apply a measured Catalog change without data loss

For each of the three builds, File apply SHALL classify an isolated full
import against the actual storage and publish a proven transition atomically.
On success it SHALL activate the staged generation, clear CONFIGSAVE and
preserve existing codes, hierarchy, references and unrelated fields.

#### Scenario: Increase the code length

- **GIVEN** an existing Catalog with stored codes and a full import changing only CodeLength from 9 to 11
- **WHEN** apply verifies the target fields, indexes and any required migration under the File lock and publishes the change
- **THEN** a CF saved with `--db` exports CodeLength 11 under the original UUID
- **AND** stored codes and references still resolve to the same records

#### Scenario: Increase the level count

- **GIVEN** a retained Catalog and a full import changing only LevelCount from 2 to 3
- **WHEN** apply verifies the hierarchy settings and storage transition under the File lock and publishes the change
- **THEN** a CF saved with `--db` exports LevelCount 3 under the original UUID
- **AND** existing parent relationships and record identities remain intact

#### Scenario: Repeat a successful apply

- **GIVEN** the staged generation is active and CONFIGSAVE is empty
- **WHEN** File apply runs again
- **THEN** it reports nothing to apply and leaves the generation, database and backup unchanged

#### Scenario: Unsupported or unsafe transition

- **GIVEN** an unverified build or layout, an additional unsupported edit or a migration that cannot preserve all data
- **WHEN** File apply evaluates the stage
- **THEN** it refuses publication before writing and explains the limitation
- **AND** the active configuration, application data, CONFIGSAVE and backup remain unchanged
