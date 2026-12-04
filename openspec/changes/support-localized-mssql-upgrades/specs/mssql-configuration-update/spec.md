## ADDED Requirements

### Requirement: Verify the installed source against the deployment bundle

The deployment verification SHALL export the active main configuration and each updated extension from the database using ibcmd-rs. It SHALL compare the complete trees with the exact deployment inputs, retaining the raw differences for review. It SHALL also compare the extension registry before and after the deployment and check the active roots of extensions outside the bundle.

#### Scenario: The export contains an unexpected source object or asset

- **GIVEN** a completed deployment on a disposable copy
- **WHEN** the active export contains an unexpected, missing or changed file, an incomplete export, or an unexpected registry change
- **THEN** the copy fails verification and the target deployment cannot use that verification as evidence.

#### Scenario: The observed differences are generated metadata or verified representation differences

- **GIVEN** a complete active export and a frozen deployment bundle
- **WHEN** the trees differ only in generated export metadata or in individually verified representations of the same content
- **THEN** the verification records those differences and confirms the source match.

### Requirement: Admit the verified EDT extension root layout

Extension import SHALL compare the native and EDT positions of an unchanged scalar ObjectBelonging as equivalent at the extension root. It SHALL preserve the meaning of every property and the order and membership of the root's child objects during round-trip verification.

#### Scenario: EDT output moves ObjectBelonging after extension purpose

- **GIVEN** a native extension root with ObjectBelonging first and an EDT root with the same scalar after ConfigurationExtensionPurpose
- **WHEN** the caller proposes an otherwise supported version change and a common-module addition
- **THEN** the root comparison accepts the layout difference and validates the proposed changes through the existing checks.

#### Scenario: The incoming root changes ownership or purpose

- **GIVEN** a native and an EDT root that differ in the ownership value or purpose
- **WHEN** the caller attempts to stage the extension
- **THEN** the comparison reports the changed property and the stage remains unmodified.

#### Scenario: EDT states the extension's existing DefaultRoles control explicitly

- **GIVEN** an active root with DefaultRoles stored as Extended and an incoming EDT root with the same role list and one valid Extended marker
- **WHEN** the caller proposes an otherwise supported root edit
- **THEN** the loader accepts the marker during comparison and verifies the same control is stored in the proposed root before accepting the round trip.

### Requirement: Update localized DetailedInformation in an extension root

Extension import SHALL support changes to the text of existing localized entries in the root DetailedInformation property when the stored root matches a supported envelope. The import SHALL compare the existing text with the source before replacing it and SHALL verify the exact resulting text by exporting the proposed image before staging it.

#### Scenario: An existing description changes with the extension version

- **GIVEN** a root with a description in multiple languages and a supported storage envelope
- **WHEN** the input updates text in an existing language, the version, or supported child membership
- **THEN** the import preserves the other language entries and the other root properties and verifies the resulting source before staging.

#### Scenario: The description does not match the supported layout

- **GIVEN** a changed description with malformed XML, unexpected storage, changed language membership, or a different old value from the active source
- **WHEN** the caller attempts to stage the extension
- **THEN** the import rejects the proposal before modifying the stage.

### Requirement: Compile newly borrowed members in an existing adopted object

The extension compiler SHALL preserve the stored parent and retained members when a supported collection gains a borrowed member. The member's descriptor SHALL carry its extension identity and base identity. A borrowed field SHALL retain its recorded type. Compilation SHALL remain a proposal until round-trip and deployment safety checks succeed.

#### Scenario: A document adopts an existing field from its base

- **GIVEN** a supported descriptor and an incoming document that adds a borrowed attribute with a declared base identity
- **WHEN** the compiler builds the proposed extension image
- **THEN** it adds the encoded field in source order and preserves the other stored collections.

#### Scenario: The input removes a member or adds an unmodeled field

- **GIVEN** an adopted object with a removed member or an unsupported addition
- **WHEN** the caller attempts to stage the extension
- **THEN** the compiler rejects the proposal before writing any stage rows.

#### Scenario: An enumeration adopts a value from its base

- **GIVEN** an adopted enumeration that retains all existing values in their original order and adds a value with a declared base identity
- **WHEN** the compiler builds the proposed extension image
- **THEN** it preserves the existing value records and places the new adopted value in source order.

### Requirement: Compare adopted metadata across the two source layouts

The source comparison SHALL accept the measured EDT 2.20 placement of ObjectBelonging in the witnessed adopted descriptor families and the measured indentation of an empty InternalInfo. It SHALL compare the object identity and the full remaining descriptor, including any nonempty InternalInfo.

#### Scenario: EDT moves the ownership property and writes indentation

- **GIVEN** two descriptors for the same adopted command or constant with the same settings
- **WHEN** the XML differs only in the measured ownership placement or whitespace in its empty InternalInfo
- **THEN** the loader regards the descriptors as equivalent.

#### Scenario: A localized adopted common module overrides its synonym

- **GIVEN** an adopted common module with an extended synonym and an extended module body
- **WHEN** the active image is exported for source comparison
- **THEN** the export includes the synonym's Extended state before the Module state and keeps the synonym value.

#### Scenario: An adopted common module records a synonym without overriding it

- **GIVEN** an adopted common module with a recorded synonym
- **WHEN** the active image is exported for source comparison
- **THEN** the export includes the synonym value without an Extended state for it.

#### Scenario: EDT leaves a retained module body's Extended state implicit

- **GIVEN** an existing adopted common module with an Extended body, a nonempty body file and an EDT descriptor that leaves the body state implicit
- **WHEN** the source and active body text and all other descriptor properties match
- **THEN** the loader preserves the active descriptor and body.
- **AND** the proposed export must retain the active descriptor and match the source body text.
- **AND** a missing or changed body, a different explicit state or a changed descriptor property remains a difference.

#### Scenario: An unchanged data composition schema uses different line endings

- **GIVEN** a source and an active data composition schema whose UTF-8 text differs only by BOM and line ending spelling
- **WHEN** the loader compares the template bodies
- **THEN** the body requires no compilation and query text changes remain differences.

### Requirement: Register interface languages from EDT Language Tool descriptors

Interface translation of EDT projects SHALL recognize a typed `V8TranslateLanguage` descriptor with `INTERFACE_ONLY` in the project's normal `src/Languages` layout. The descriptor's name and code SHALL pass validation, and a conflicting registration SHALL be reported.

#### Scenario: An extension inherits an interface language stored in a separate file

- **GIVEN** an EDT source whose `Configuration.mdo` lacks a target language and a valid `.tlx` descriptor for that language in its base project
- **WHEN** the interface translation validates the target language
- **THEN** the target language is available to the extension.
- **AND** a malformed descriptor or a file naming a different language does not register the requested language.

### Requirement: Preserve the recorded ChangeAndValidate form interceptor

The adopted-form reader and writer SHALL round-trip native code 3 with a nonempty first event handler and the witnessed single `After` continuation when present. Unsupported handler combinations SHALL still be refused.

#### Scenario: A form has ChangeAndValidate followed by After

- **GIVEN** a form event with a `ChangeAndValidate` handler followed by an `After` handler
- **WHEN** the source is compiled and the resulting form is exported
- **THEN** both handlers retain their call types and their order.
