## ADDED Requirements

### Requirement: Empty DCS pictures follow an explicit build policy

The system SHALL select the evidenced empty DCS picture spelling independently
of the XML2.21 dialect from an explicit target build policy, and SHALL use that
same policy for compilation readback and staged export verification.

#### Scenario: The target is1150
- **GIVEN** native clean-room1150 source containing empty and named DCS pictures
- **WHEN** verified import or export explicitly selects8.5.1.1150
- **THEN** empty values keep the stored native spelling
- **THEN** named values retain their readable kind and the complete native template is reproduced

#### Scenario: The target is1529
- **GIVEN** native clean-room1529 source containing empty and named DCS pictures
- **WHEN** verified import or export explicitly selects8.5.1.1529
- **THEN** empty values use the current readable spelling and complete native output is preserved

#### Scenario: Historical stored-empty source is imported into 1529
- **GIVEN** an XML2.21 source or typed EDT project containing the measured 1150 empty standard appearance Picture value with only the qualified type attribute
- **WHEN** verified import explicitly selects8.5.1.1529
- **THEN** the staged export must match the native readable empty value and preserve the entire remaining document
- **AND** the source project is unchanged
- **AND** a source with unknown attributes, payload or other unmeasured picture shape still fails atomically

### Requirement: Policy selection preserves fail-closed validation

The system SHALL refuse missing or unknown XML2.21 build policy declarations,
unmodeled picture shapes and a named picture whose kind cannot be proven.
It SHALL retain complete inverse and staged source equality checks.

#### Scenario: A policy or source shape is unsupported
- **GIVEN** an unsupported policy declaration, unknown attribute or missing picture kind context
- **WHEN** the operation resolves or validates it
- **THEN** it refuses without publishing a rewritten document or changing the infobase

#### Scenario: No platform was selected
- **GIVEN** an existing unprofiled XML2.21 codec caller
- **WHEN** it converts a measured empty picture
- **THEN** it keeps the legacy current-readable API behavior
