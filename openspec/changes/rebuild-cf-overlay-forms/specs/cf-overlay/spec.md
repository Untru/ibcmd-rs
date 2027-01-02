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
