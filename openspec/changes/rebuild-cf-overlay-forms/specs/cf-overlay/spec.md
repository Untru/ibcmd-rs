## ADDED Requirements

### Requirement: Replace a complete managed form

CF and CFE overlay SHALL keep the packed row for unchanged exported XML
and rebuild edits with the import writer using the supplied XML defaults.

#### Scenario: Unchanged XML
- **GIVEN** a managed form including its stored module
- **WHEN** the supplied XML matches the stored export in its own dialect
- **THEN** the packed row remains byte identical without target admission, inverse name lookup, Items validation or import

#### Scenario: Build without a known button spelling
- **GIVEN** XML 2.21 or 2.22 and no build profile establishing the default-button spelling
- **WHEN** the request matches a complete export with or without `ButtonImportance` set to `Main`
- **THEN** overlay keeps the packed row, including for a build with format evidence only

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

#### Scenario: Implicit default button importance
- **GIVEN** an edited modern form with a default button and no explicit importance
- **WHEN** the target build adds `Main` for an implicit default and the complete alternate export matches the request
- **THEN** overlay accepts the edit after the same diagnostic and embedded file checks

#### Scenario: Omission on export
- **GIVEN** a changed form
- **WHEN** export reports a new diagnostic or one naming a requested property
- **THEN** overlay refuses with the property and element and writes no output

#### Scenario: Disappearing diagnostic
- **GIVEN** an omitted property absent from the request
- **WHEN** its diagnostic disappears on rebuild
- **THEN** overlay warns about the reset if the same element remains under the same owner and skips the warning for a deleted element

#### Scenario: Embedded files
- **GIVEN** a reference to an Items file in the form or BaseForm
- **WHEN** that owner lacks the file or the rebuilt bytes differ
- **THEN** overlay names the file and writes no output

#### Scenario: Changed descriptors
- **GIVEN** a batch with descriptor and form replacements
- **WHEN** a form needs a declaration
- **THEN** overlay uses the updated owned descriptors and refuses with the failed descriptor and reason if unavailable

#### Scenario: Descriptor lookup on demand
- **GIVEN** an unrelated unreadable descriptor and copied enumerations sharing value UUIDs
- **WHEN** an edit needs a descriptor referring to one of those values
- **THEN** overlay resolves the value under its declaring owner without requiring export of unrelated descriptors

#### Scenario: Uncertain descriptor ownership
- **GIVEN** an ambiguous descriptor path or uncertain ownership
- **WHEN** the writer looks up that path, even optionally
- **THEN** overlay reports the path and reason and publishes nothing

#### Scenario: Hidden handlers
- **GIVEN** stored hidden call types or duplicate bindings
- **WHEN** a rebuild resets them
- **THEN** the report identifies the affected event and owner

#### Scenario: Literal line breaks
- **GIVEN** a multiline text in a replacement
- **WHEN** the stored or rebuilt export differs only by literal CRLF versus LF
- **THEN** comparison accepts it and a line-ending-only edit preserves the packed row
- **AND** the writer receives the original request for other edits and comparison keeps `&#13;` distinct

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

#### Scenario: Unknown Configuration tuple
- **GIVEN** a readable configuration identity, an unknown tuple and no explicit platform
- **WHEN** XML 2.20 changes a form
- **THEN** the stored form root determines the layout and a required descriptor that cannot be decoded still blocks publication

#### Scenario: Explicit platform
- **GIVEN** XML 2.20 and an explicit target
- **WHEN** the form changes
- **THEN** 8.3.27 writes root 50 and 8.5 writes root 59 regardless of the previous root

#### Scenario: Incompatible platform
- **GIVEN** an explicit target older than the requested XML dialect
- **WHEN** the form changes
- **THEN** overlay names the form, dialect and target and publishes nothing

### Requirement: Verify packed copies and identify the output

Raw DEFLATE overlays with form requests SHALL verify the archive layout
and physical records before publication and report the output file digest.

#### Scenario: Packed copy
- **GIVEN** rows copied without decoding
- **WHEN** overlay reopens the temporary archive
- **THEN** it checks layout, row count, names in order, headers and packed data including absence, without asserting that copied data inflates
- **AND** any mismatch prevents publication

#### Scenario: Report versions
- **GIVEN** a successful overlay with outer `schema_version` 1
- **WHEN** the packed copy path is used
- **THEN** `overlay.schema_version` is 2 with `output_archive_sha256` and no `output_image_sha256`
- **AND** full-image overlays retain section version 1 with `output_image_sha256`
