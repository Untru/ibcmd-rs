## ADDED Requirements

### Requirement: Add one value to an existing File enumeration

The exclusive File publisher SHALL support a selected stage that inserts
one fresh scalar EnumValue into the existing ordinary Enum's value list on
8.3.27.2214 and 8.5.1.1529. All retained values SHALL keep their complete
records and reference identities. The existing typed ordinal relation,
Registry and XDTO SHALL reflect the staged order and new membership in the
same atomic File publication.

#### Scenario: One value is inserted among retained values

- **GIVEN** an applied ordinary Enum whose declared children are values and
  a complete File preimage for its generated relation, Registry and XDTO
- **WHEN** one fresh value is staged with every existing value retained and
  the stage is applied exclusively
- **THEN** the resulting source, generated ordinals and service records
  SHALL match the new declaration and unrelated records SHALL be preserved
- **AND** the prior staged File generation SHALL be recoverable from the
  exact backup, and repeating a settled apply SHALL preserve the File bytes

#### Scenario: The addition cannot be bound to the retained enumeration

- **GIVEN** a value identity collision, changed retained record, removed
  value, unrelated staged change, or drifted physical or service preimage
- **WHEN** the selected addition is staged or planned for File publication
- **THEN** the tool SHALL refuse the addition while preserving the active
  generation and its existing backup
