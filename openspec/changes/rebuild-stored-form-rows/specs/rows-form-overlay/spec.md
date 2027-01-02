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

#### Scenario: Several candidate owners
- **GIVEN** a composite attribute or a register record set path
- **WHEN** lookup tries the possible owners
- **THEN** a found owner supplies the binding context
- **AND** only NotFound from every candidate qualifies as a missing file

#### Scenario: Missing files in a partial tree
- **GIVEN** an absent constant, register, owner, defined type, chart style or command group file
- **WHEN** the native writer cannot resolve that reference
- **THEN** the missing input remains typed through import
- **AND** a malformed file or unknown member alone cannot authorize a stored edit

#### Scenario: Platform chart colour
- **GIVEN** a chart colour with a platform style name
- **WHEN** the configuration has no style of that name
- **THEN** the native writer uses the platform colour
- **AND** a present configuration style takes precedence and must be readable

#### Scenario: A native rewrite in a stored edit
- **GIVEN** a stored edit with duplicate handlers or an automatic button background
- **WHEN** stored lists match in order and properties match by name after handler projection and import normalization
- **THEN** verification accepts it with the ordinary handler warnings

#### Scenario: A verified stored edit skips requested changes
- **GIVEN** a missing input that permits a stored edit
- **WHEN** the normalized XML nodes differ, including a swap of controls with different tags
- **THEN** verification refuses the stage and names the missing input
- **AND** it lists all remaining differences against the normalized request
- **AND** only compatibility forms bypass the file listing limit

#### Scenario: Readback without name indexes
- **GIVEN** a stored edit without stage verification
- **WHEN** the importer reads the result using the requested XML dialect and adoption facts
- **THEN** it warns about every comparable difference and continues
- **AND** it counts references requiring names separately from differences

#### Scenario: Comparison fails without verification
- **GIVEN** a successful stored edit in an unverified SQL or file load
- **WHEN** export without names or comparison fails for any reason
- **THEN** the load continues with a "could not compare: <reason>" warning
- **AND** a refusal by the stored writer itself still stops the load

#### Scenario: Verified export fails
- **GIVEN** a stored edit in a verified SQL or file load
- **WHEN** the complete export with names fails
- **THEN** verification refuses the load and reports the reason for the stored edit
