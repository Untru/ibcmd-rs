## ADDED Requirements

### Requirement: Publish framed common data composition schemas
The ordinary first publisher SHALL bind each DataCompositionSchema
CommonTemplate to its declared body, validate its complete compressed
stream, native frame and XML document roles, then preserve its stored bytes.
An unframed source document SHALL NOT qualify as a stored schema.

#### Scenario: Publish a schema through both input routes
- **GIVEN** an ordinary common schema compiled on either supported dialect
- **WHEN** the first apply promotes XML or CF into a new infobase
- **THEN** its owner appears in the service registry
- **AND** the stored body matches the staged bytes
- **AND** the schema source survives active export and CF reload

#### Scenario: Reject a malformed frame before writing
- **WHEN** a role, count, size, owner or suffix fails validation
- **THEN** publication refuses before mutating the active configuration

#### Scenario: Replay a schema without editing it
- **WHEN** a full reimport supplies an unchanged binding and physical parts
- **THEN** validate the same stored representation
- **AND** keep schema edits outside the scalar route
