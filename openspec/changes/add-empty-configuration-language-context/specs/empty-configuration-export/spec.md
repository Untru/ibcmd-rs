## ADDED Requirements

### Requirement: Explicit platform language context

When generating the default configuration for an empty Config table, the
exporter SHALL use a nonempty `IBCMD_RS_LANGUAGE` first, a caller-selected
`IBCMD_RS_1C_CONF` second, and the OS language fallback last. It SHALL read
only the SystemLanguage setting in the selected file. The file SHALL be UTF-8
with an optional BOM and support case-insensitive ru, en, and System values.
The exporter SHALL work without 1C installed.

#### Scenario: Explicit settings disagree with the OS language
- **GIVEN** a selected conf.cfg declares Russian and the OS language is English
- **WHEN** an empty configuration is exported without a language override
- **THEN** the exporter writes the Russian default configuration

#### Scenario: An explicit override wins
- **GIVEN** a selected conf.cfg declares Russian and `IBCMD_RS_LANGUAGE` is en
- **WHEN** an empty configuration is exported
- **THEN** the exporter writes the English default configuration without reading conf.cfg

#### Scenario: The context defers to the operating system
- **GIVEN** there is no override and the selected file specifies System or omits SystemLanguage
- **WHEN** an empty configuration is exported
- **THEN** the exporter uses the operating-system language resolver

#### Scenario: The selected context is unusable
- **GIVEN** there is no override and the file is unreadable or has a duplicate or unsupported SystemLanguage
- **WHEN** an empty configuration is exported
- **THEN** the export fails before creating or modifying output files
