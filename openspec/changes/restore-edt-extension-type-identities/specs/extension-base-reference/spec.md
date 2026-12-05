## ADDED Requirements

### Requirement: Explicit prior extension type identities

CFE bootstrap SHALL accept an optional read-only XML export of the same
extension as `--extension-source`. It SHALL complete entirely absent
generated type identities of an adopted information register only when
the extension, XML dialect, object and adopted base identities match.

#### Scenario: Complete a sparse register with its prior type identities

- **GIVEN** an adopted information register with no generated type declarations in the input
- **WHEN** the supplied matching prior extension supplies the complete generated type pairs
- **THEN** the CFE contains those exact pairs and the verification export proves the input plus those pairs.

#### Scenario: Reject a mismatching witness

- **GIVEN** an input descriptor without generated types
- **WHEN** the supplied prior extension or register has a mismatching identity or incomplete pairs
- **THEN** CFE publication is refused without using the main configuration's IDs as a fallback.

#### Scenario: Preserve authored generated types

- **GIVEN** an input descriptor with generated type declarations already present
- **WHEN** compilation also receives a prior reference
- **THEN** the prior reference does not replace any authored declaration.
