## ADDED Requirements

### Requirement: Schema-bound edits of existing metadata

For a supported saved ordinary descriptor the compiler SHALL map each explicit supported direct scalar through its resolved field and matching revision, preserving unrelated stored values and identity.

#### Scenario: Editing an existing owner

- **GIVEN** an ordinary object in a saved CF and a matching XML descriptor with unchanged children
- **WHEN** a declared direct scalar changes to another valid value
- **THEN** a second read observes the requested value, unchanged UUID and unchanged unrelated data
- **AND** changing the property back restores the original semantic value

#### Scenario: A missing property does not specify an edit

- **GIVEN** a stored scalar and a descriptor without its tag
- **WHEN** the base-preserving patch is prepared
- **THEN** the scalar is not overwritten with a guessed default
- **AND** the existing full-tree check still refuses any unfaithful output

#### Scenario: Invalid or ambiguous scalar

- **GIVEN** a selected direct scalar in a supported ordinary descriptor
- **WHEN** the input cannot be safely mapped or the scalar value is invalid
- **THEN** the operation fails without publishing a changed CF
