## ADDED Requirements

### Requirement: Replace a complete managed form

CF and CFE overlay SHALL keep the packed row for unchanged exported XML
and rebuild edits with the import writer using the supplied XML defaults.

#### Scenario: Unchanged XML
- **GIVEN** a managed form including its stored module
- **WHEN** the exported XML is supplied unchanged
- **THEN** the packed row remains byte identical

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

#### Scenario: Container layout
- **GIVEN** XML 2.20 in an 8.5 container
- **WHEN** a form changes
- **THEN** overlay writes root 59 and names reset 8.5 properties in warnings or refuses with a reason before publication

#### Scenario: Changed descriptors
- **GIVEN** a batch with descriptor and form replacements
- **WHEN** a form needs a declaration
- **THEN** overlay uses the updated owned descriptors and refuses with the failed descriptor and reason if unavailable

#### Scenario: Hidden handlers
- **GIVEN** stored hidden call types or duplicate bindings
- **WHEN** a rebuild resets them
- **THEN** the report identifies the affected event and owner
