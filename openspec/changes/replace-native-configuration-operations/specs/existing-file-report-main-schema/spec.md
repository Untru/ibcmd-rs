## ADDED Requirements

### Requirement: Primary Report schema lifecycle in an ordinary File generation

The File backend SHALL publish one nil-to-Template or Template-to-nil
change of the primary composition schema of a retained Report on
8.3.27.2214 and 8.5.1.1529, with the full corresponding descriptor and
body inventory bound to the held state.

#### Scenario: A retained Report adds its first primary schema

- **GIVEN** a held ordinary File generation and a retained Report whose primary schema reference is nil
- **WHEN** import and apply add one declared owned DataCompositionSchema Template with its complete body and otherwise preserve the metadata and source state
- **THEN** File atomically publishes the Report, Template and body, the verified ordered Registry change and matching HelpProps reference, with unchanged physical schema, other data and a reopenable prior-image backup

#### Scenario: The same Report removes its primary schema

- **GIVEN** the held inverse state with the exact reference and typed body of the one measured owned Template
- **WHEN** import and apply remove that declared Template descriptor and body and restore the nil reference
- **THEN** File atomically removes only the proved descriptor and body and restores the Registry and HelpProps semantics while preserving unrelated records and physical data

#### Scenario: Ownership or held preimages differ

- **GIVEN** a missing or differently owned body, a mixed change, wrong profile, inconsistent versions or deletion entries, or stale Registry or HelpProps state
- **WHEN** the File planner validates publication
- **THEN** it SHALL refuse before replacing the held File image or its backup

#### Scenario: The resulting source is imported and applied again

- **GIVEN** a settled File image matching the selected Report source
- **WHEN** the same source is imported and applied again
- **THEN** the File image and existing backup remain byte-identical
