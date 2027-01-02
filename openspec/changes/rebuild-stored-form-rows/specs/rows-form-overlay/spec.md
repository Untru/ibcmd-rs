## MODIFIED Requirements

### Requirement: Patch one existing packed managed form row

The CLI SHALL compare the complete Form.xml with the selected row's export,
rebuild changes using the native writer and verify the resulting export
before publishing a single packed row in a new directory.

#### Scenario: An unchanged export
- **GIVEN** a supported single row and its identical standalone export
- **WHEN** rows overlay runs without a base container
- **THEN** it publishes the original packed bytes without invoking the writer

#### Scenario: An omitted property
- **GIVEN** a self-contained form with a non-default property
- **WHEN** the complete replacement omits that property
- **THEN** the rebuilt form uses the default and keeps the stored module

#### Scenario: Resolved references
- **GIVEN** a changed form that uses a metadata name or an item picture
- **WHEN** the supplied --base-cf provides the required context
- **THEN** the writer resolves the reference and verifies the resulting form

#### Scenario: Missing context
- **GIVEN** a changed form that needs external names
- **WHEN** rows overlay runs without a container
- **THEN** it names --base-cf and publishes no row

#### Scenario: Rejected input
- **GIVEN** an invalid key, missing or multipart row, incompatible XML, unsupported body, failed read-back or existing destination
- **WHEN** rows overlay runs
- **THEN** it fails without publishing or overwriting any row

## ADDED Requirements

### Requirement: Diagnose stored managed form imports

Stored imports SHALL preserve the native writer's reason on failure and
report any compatibility patch for missing inputs or layout defaults.

#### Scenario: Held metadata tree
- **GIVEN** an absent role file and a supplied external role binding
- **WHEN** the compiler resolves a form against the held tree
- **THEN** it uses the binding and keeps an unreadable file distinct from an absent one

#### Scenario: Unsupported edit
- **GIVEN** an undeclared form command in a complete replacement
- **WHEN** the native writer rejects the command
- **THEN** staging fails with the command name

#### Scenario: Module alone
- **GIVEN** a stored form and only a module change
- **WHEN** the compiler stages the module
- **THEN** the inflated bytes outside the module field are unchanged

#### Scenario: A partial import with item pictures
- **GIVEN** a stored form, its item files and a storage UUID without a source tree
- **WHEN** the compiler retries resolution
- **THEN** the writer can use the supplied pictures and the UUID together

#### Scenario: A stored edit skips requested changes
- **GIVEN** a missing input that permits a stored edit
- **WHEN** its strict export differs from Form.xml
- **THEN** verification lists the affected elements and properties and refuses the stage
- **AND** a route without verification or with permitted --no-verify lists the differences in a warning and continues

#### Scenario: A stored edit cannot be exported
- **GIVEN** a partial row that supports an isolated range edit
- **WHEN** strict export of the result fails
- **THEN** staging refuses the row even without stage verification
