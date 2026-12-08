## ADDED Requirements

### Requirement: Reorder retained PostgreSQL Enum values

The PostgreSQL publisher SHALL support a measured isolated permutation of
the existing values of one ordinary Enum on 8.3.27.2214 and 8.5.1.1529.
It SHALL retain the complete value records, schema, reference identities and
physical relation, and publish the ordinal change and affected service rows
under the same PostgreSQL transaction.

#### Scenario: Apply and restore a retained value order

- **GIVEN** a settled ordinary PostgreSQL configuration and a complete
  verified stage changing only the retained Enum value order
- **WHEN** the tool applies the configuration exclusively
- **THEN** the complete generated ordinal set SHALL match the stage and
  unrelated data and the relation definition and identity SHALL be preserved
- **AND** the sealed recovery artifact SHALL restore the exact original
  staged metadata, service rows and ordinal set under held locks

#### Scenario: An unproven stage or recovery target

- **GIVEN** changed membership, unrelated staged changes, a drifted bound
  preimage or postimage, or an unsupported recovery artifact
- **WHEN** the tool attempts PostgreSQL publication or restoration
- **THEN** it SHALL refuse without publishing any of the proposed changes
