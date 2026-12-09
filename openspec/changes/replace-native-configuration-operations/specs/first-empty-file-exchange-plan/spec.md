## ADDED Requirements

### Requirement: First File publication of an empty ordinary ExchangePlan

The own File publisher SHALL create the current-node relation for the
measured first-publication ExchangePlan on 8.3.27.2214 and 8.5.1.1529.

#### Scenario: Publish a complete first stage

- **GIVEN** an unapplied File infobase with a complete first stage declaring one ordinary empty ExchangePlan with the measured descriptor framing
- **WHEN** first configuration publication is requested for either measured build
- **THEN** the publisher SHALL allocate and populate the exact Node relation and indexes
- **AND** the node SHALL have a fresh reference, the declared ThisNode identity, native File rowversion and publication clock
- **AND** the publisher SHALL preserve the exact original stage in the verified backup
- **AND** apply with an empty stage SHALL return without changing the database or its backup.

#### Scenario: Refuse an unproved first stage

- **GIVEN** a first stage with inconsistent ExchangePlan ownership, a malformed record or an unproved physical shape
- **WHEN** publication is requested
- **THEN** the publisher SHALL refuse before changing the database or its backup.
