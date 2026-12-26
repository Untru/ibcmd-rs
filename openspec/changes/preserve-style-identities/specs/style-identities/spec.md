## ADDED Requirements
### Requirement: Stored style identities
StyleItem and PaletteColor SHALL preserve physical codes, palette indices and
style UUIDs through brace decoding and encoding without an object index.

#### Scenario: Renamed style
- **GIVEN** a color or font referring to a style UUID
- **WHEN** its name changes to a built-in spelling
- **THEN** XML and EDT use the current name and brace retains the UUID

#### Scenario: Invalid target
- **GIVEN** a missing UUID or a target of the wrong kind
- **WHEN** the completed index is checked for export
- **THEN** the reference is rejected before output and no file is published
