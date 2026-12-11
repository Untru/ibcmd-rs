## ADDED Requirements

### Requirement: Compile inline ExternalDataSource functions to an ordinary CF

The standalone XML to CF route SHALL preserve the measured inline
ExternalDataSource Function layout on 8.3.27.2214 and 8.5.1.1529.

#### Scenario: Compile a complete source with inline functions

- **GIVEN** an ordinary configuration source with a closed ExternalDataSource owner and inline Function records with the measured String or Boolean type shape
- **WHEN** the standalone source import is requested for its matching platform
- **THEN** the compiler SHALL preserve the owner and function identities, order, return flags, types and expression text
- **AND** the publisher SHALL verify the complete rendered source tree before creating the CF.

#### Scenario: Refuse unclaimed or ambiguous source

- **GIVEN** an ExternalDataSource source with mismatched namespaces, duplicate identities, malformed function properties or an unsupported child
- **WHEN** the standalone source import is requested
- **THEN** the publisher SHALL refuse before creating the output CF.
