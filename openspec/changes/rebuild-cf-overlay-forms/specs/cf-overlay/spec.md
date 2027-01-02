## ADDED Requirements

### Requirement: Replace a complete managed form

CF and CFE overlay SHALL keep the packed row for unchanged exported XML
and rebuild edits with the import writer using the supplied XML defaults.

#### Scenario: Unchanged XML
- **GIVEN** a managed form including its stored module
- **WHEN** the supplied XML matches the stored export in its own dialect
- **THEN** the packed row remains byte identical without target admission, inverse name lookup, Items validation or import

#### Scenario: Omitted property
- **GIVEN** a stored nondefault property
- **WHEN** the replacement omits the property
- **THEN** import defaults apply and the raw module remains intact

#### Scenario: Unsupported input
- **GIVEN** an incompatible dialect, unresolved required metadata or an edit that cannot round-trip
- **WHEN** overlay attempts replacement
- **THEN** it names the failure and publishes no output

### Requirement: Verify the complete replacement

Overlay SHALL check the edited form and its BaseForm against their own
stored export diagnostics and embedded files before publication.

#### Scenario: Omission on export
- **GIVEN** a changed form
- **WHEN** export reports a new diagnostic or one naming a requested property
- **THEN** overlay refuses with the property and element and writes no output

#### Scenario: Embedded files
- **GIVEN** a reference to an Items file in the form or BaseForm
- **WHEN** that owner lacks the file or the rebuilt bytes differ
- **THEN** overlay names the file and writes no output

#### Scenario: Changed descriptors
- **GIVEN** a batch with descriptor and form replacements
- **WHEN** a form needs a declaration
- **THEN** overlay uses the updated owned descriptors and refuses with the failed descriptor and reason if unavailable

#### Scenario: Hidden handlers
- **GIVEN** stored hidden call types or duplicate bindings
- **WHEN** a rebuild resets them
- **THEN** the report identifies the affected event and owner

#### Scenario: Literal line breaks
- **GIVEN** a multiline text in a replacement
- **WHEN** storage changes the text's line breaks
- **THEN** read-back detects the difference and refuses publication

#### Scenario: Independent adoption error
- **GIVEN** an adopted form with an incompatible BaseForm dialect
- **WHEN** the writer rejects it
- **THEN** the report names the dialect error without claiming that main configuration declarations are missing

#### Scenario: Unchanged report
- **GIVEN** only unchanged Form.xml requests
- **WHEN** overlay writes the output
- **THEN** the report counts the requests and reports no changed rows or updated service entries

### Requirement: Select storage per changed form

CF and CFE overlay SHALL select each edited form's layout independently of
other forms and service compatibility. An explicit target platform SHALL
take precedence over the inferred layout.

#### Scenario: Carried classic form
- **GIVEN** a stored root 49 or 50, even under Configuration tuple 68
- **WHEN** XML 2.21 or 2.22 changes the form without an explicit target
- **THEN** overlay writes root 59 and warns that this form moved to the 8.5 layout

#### Scenario: Mixed layouts
- **GIVEN** roots 50 and 59 under tuple 68
- **WHEN** XML 2.20 changes both without an explicit target
- **THEN** the roots remain 50 and 59 respectively and warnings name reset 8.5 properties

#### Scenario: Modern configuration tuple
- **GIVEN** tuple 76 or 79 with any supported form layout
- **WHEN** XML 2.20 changes the form without an explicit target
- **THEN** overlay writes root 59 and warns about reset properties or names the failure and publishes nothing

#### Scenario: Explicit platform
- **GIVEN** XML 2.20 and an explicit target
- **WHEN** the form changes
- **THEN** 8.3.27 writes root 50 and 8.5 writes root 59 regardless of the previous root

#### Scenario: Incompatible platform
- **GIVEN** an explicit target older than the requested XML dialect
- **WHEN** the form changes
- **THEN** overlay names the form, dialect and target and publishes nothing
