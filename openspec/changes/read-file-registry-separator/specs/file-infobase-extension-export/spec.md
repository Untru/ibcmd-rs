## ADDED Requirements

### Requirement: Read a file extension with an inactive separation pair

The exporter SHALL accept the measured pair only for source reads with matching registry layouts and disabled separation on every live row.

#### Scenario: An installed extension with inactive separation

- **GIVEN** matching registries with a disabled separation flag and a present zero separator
- **WHEN** a named installed extension is exported
- **THEN** every file SHALL match native output and the database SHALL remain unchanged

#### Scenario: An unknown or active separator

- **WHEN** either registry has an unknown layout or any live row has an active or unclassified separator
- **THEN** the reader SHALL refuse before publishing output
