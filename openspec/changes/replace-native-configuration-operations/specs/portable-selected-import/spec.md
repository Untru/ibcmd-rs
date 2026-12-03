## ADDED Requirements

### Requirement: Native-free selected-file import

`infobase config import files` SHALL stage selected configuration sources on
File and PostgreSQL without a platform process, preserving the effective
configuration and prior unselected staged changes. A listed descriptor SHALL
load its object tree, and selecting the root descriptor SHALL load the whole
configuration. Partial mode SHALL keep absent bodies and skip absent listed
files; otherwise absent selected bodies SHALL be removed according to the
metadata ownership rules. The complete resulting tree SHALL be validated
against an own export and the backend shall atomically publish the stage.

#### Scenario: Sparse source and subsequent import

- **GIVEN** an applied configuration and a source directory containing only an edited body
- **WHEN** the caller imports that body and later imports a different file into the same pending stage
- **THEN** both changes are staged, with unselected configuration sources preserved

#### Scenario: Missing file in partial mode

- **GIVEN** a pending stage and a listed file that is absent from the source directory
- **WHEN** partial mode is selected
- **THEN** the absent file is skipped without changing the pending stage

#### Scenario: Invalid selected source

- **GIVEN** an existing configuration and a selected path outside the source root, an inconsistent stage, or a source that cannot round-trip
- **WHEN** the caller imports selected files
- **THEN** the operation refuses before publishing any mutation
