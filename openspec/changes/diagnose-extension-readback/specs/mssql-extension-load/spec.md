## ADDED Requirements

### Requirement: Report complete rejected readback

A refused extension readback SHALL identify every differing file without
printing data values.

#### Scenario: More than twenty differences

- **GIVEN** a staged candidate with more than twenty mismatched XML files
- **WHEN** validation compares the source and the proposed export
- **THEN** each file is reported with the first differing node, class and byte offsets
- **AND** no database changes are made

#### Scenario: Missing file or non-XML content

- **GIVEN** a missing file or a binary mismatch
- **WHEN** readback fails
- **THEN** report the missing side or differing byte position without contents
- **AND** reject the entire candidate
