## ADDED Requirements

### Requirement: Preserve command reference identity

The storage codec SHALL read and write pictures and command groups without
a name resolver or target index, preserving the physical source and wrapper.

#### Scenario: Write a picture without upgrading it

- **GIVEN** a supported picture revision with a zero, known code, UUID or literal source
- **WHEN** the field is decoded, encoded and read again
- **THEN** the source, presence, coordinates, transparency and wrapper survive

#### Scenario: Defer validation of links

- **GIVEN** a syntactically valid picture or command group UUID
- **WHEN** the target is unresolved or renamed
- **THEN** writing preserves the UUID and the later validator can check its target kind

#### Scenario: Reject malformed records

- **GIVEN** an unknown code, invalid UUID or unsupported wrapper arity
- **WHEN** decoding a field
- **THEN** the codec returns a structural error and publishes no value

### Requirement: Preserve consumer interfaces

The change SHALL preserve existing command projections.

#### Scenario: Project previously supported commands

- **GIVEN** a command or command group on either supported platform line
- **WHEN** projected by an existing XML, EDT or .si consumer
- **THEN** its names and field semantics remain unchanged
