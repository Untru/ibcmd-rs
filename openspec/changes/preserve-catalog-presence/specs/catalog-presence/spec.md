## ADDED Requirements

### Requirement: Preserve ordinary Catalog scalar presence

Designer XML conversion SHALL distinguish omitted CheckUnique, Autonumbering,
CodeLength and LevelCount from explicit false or zero and invalid empty text.

#### Scenario: Incomplete input

- **GIVEN** an ordinary Catalog without a required scalar
- **WHEN** converting through IR
- **THEN** the input has no such value and no editor default is emitted in its place

#### Scenario: No trustworthy value

- **GIVEN** an empty or omitted required scalar and no proven fallback
- **WHEN** creating, replacing or importing the selected descriptor
- **THEN** the operation fails without publishing the change

### Requirement: Preserve stored values

The writer SHALL use the named field in the actual revision and preserve
unrelated properties and identity.

#### Scenario: Explicit zero

- **GIVEN** a catalog with input by description
- **WHEN** CodeLength is explicitly zero
- **THEN** re-export after storage contains CodeLength equal to zero

#### Scenario: Missing slot

- **GIVEN** a revision without the requested field
- **WHEN** preparing a scalar edit
- **THEN** no other slot is used in its place

#### Scenario: Editor selection of a Catalog file

- **GIVEN** a stored catalog and changes to both its descriptor and an unselected file
- **WHEN** preparing a plan with only the catalog descriptor selected
- **THEN** a valid explicit edit can be published and read back with unselected data unchanged
- **AND** preparation with an omitted or empty required scalar fails without changing the database
