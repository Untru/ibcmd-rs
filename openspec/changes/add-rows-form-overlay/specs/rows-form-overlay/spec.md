## ADDED Requirements

### Requirement: Patch one existing packed managed form row

The CLI SHALL apply a managed Form.xml to an existing packed row using the CF
overlay patcher, without creating an intermediate CF or rebuilding an empty stage.

#### Scenario: An edit changes AutoTitle
- **GIVEN** a single packed UUID.0 row and compatible managed form XML
- **WHEN** rows overlay applies an AutoTitle change
- **THEN** the new directory contains only UUID.0__part0.bin and its inflated bytes match CF overlay

#### Scenario: The patch leaves the body unchanged
- **GIVEN** a supported existing row
- **WHEN** the compiled body equals its original inflated bytes
- **THEN** the original packed bytes are published unchanged

#### Scenario: The source cannot be patched
- **GIVEN** a missing, unsupported or multipart body, invalid key, incompatible XML or existing destination
- **WHEN** rows overlay runs
- **THEN** it fails without publishing or replacing any row
