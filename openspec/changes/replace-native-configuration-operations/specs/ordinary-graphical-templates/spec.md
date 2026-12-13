## ADDED Requirements

### Requirement: Validate ordinary graphical templates before activation
The ordinary first publisher SHALL verify each declared graphical schema
against its owner and storage layout before activation. It SHALL preserve
the original body and publish the descriptor in the service registry.

#### Scenario: Publish an embedded picture
- **GIVEN** a common graphical template with an embedded PNG or GIF
- **WHEN** a fresh infobase applies staged XML or CF on either supported dialect
- **THEN** the active body is byte-identical to the staged body
- **AND** its image survives export and reimport

#### Scenario: Reject damaged storage
- **GIVEN** a malformed scheme, unrecognized drawing record, invalid image envelope or trailing data
- **WHEN** the first publisher validates the staged generation
- **THEN** validation fails before any active or service row changes

### Requirement: Keep empty template declarations distinct from payloads
The ordinary first publisher SHALL admit measured empty template declarations
without manufacturing a body. Any present body SHALL require its own codec.

#### Scenario: Publish a declared template without a body
- **GIVEN** a declared HTMLDocument, AddIn or DataCompositionAppearanceTemplate with no body
- **WHEN** the configuration is first applied
- **THEN** its descriptor is registered and its body row remains absent

#### Scenario: Refuse an unexpected payload
- **GIVEN** an otherwise valid descriptor with an unsupported payload
- **WHEN** the first publisher checks the body
- **THEN** it fails before any active or service row changes
