## ADDED Requirements

### Requirement: Publish an explicit CommonModule flag change

File apply SHALL publish an isolated selected change of an existing
CommonModule.ClientOrdinaryApplication in either direction on 8.3.27.2214,
8.5.1.1150 and 8.5.1.1529 without changing the database schema.

#### Scenario: Publish the pending value

- **GIVEN** a selected descriptor import has staged the opposite boolean and the active CF still holds the original value
- **WHEN** File apply succeeds
- **THEN** the active CF saved with `--db` exports the requested value under the same UUID and preserves the module body and unrelated sources
- **AND** the active generation advances and CONFIGSAVE is empty

#### Scenario: Repeat apply

- **GIVEN** the change has been published and no further edits are pending
- **WHEN** File apply runs again
- **THEN** it reports nothing to apply and leaves the generation, active tree, index, database and backup unchanged

### Requirement: Preserve a refused File stage

File apply SHALL reject invalid owner or version bindings and unsupported
changes before writing.

#### Scenario: Refuse an invalid or unsupported transition

- **GIVEN** a staged edit has a mismatched owner, an invalid version or an unsupported additional change
- **WHEN** File apply evaluates the edit
- **THEN** it reports failure and preserves the active configuration, pending rows, database and backup
