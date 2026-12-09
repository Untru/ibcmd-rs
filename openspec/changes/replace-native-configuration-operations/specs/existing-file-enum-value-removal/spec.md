## ADDED Requirements

### Requirement: Remove one value from an existing File enumeration

The exclusive File publisher SHALL support a stage that removes one
existing scalar EnumValue from an ordinary retained Enum on 8.3.27.2214
and 8.5.1.1529. The remaining values SHALL keep their complete records,
reference identities and relative order. The generated ordinal relation,
Registry, XDTO and affected supported physical references SHALL be
updated in one atomic File publication.

#### Scenario: A removed value has typed dependent references

- **GIVEN** a sealed File configuration with held Enum storage and
  supported populated dependent Constant rows
- **WHEN** a stage removes one value and leaves the other declarations
  unchanged, then is applied exclusively
- **THEN** a simple reference to that value SHALL become an empty
  reference and an active union reference to that value SHALL become
  Undefined
- **AND** other scalar, retained and unrelated Enum values SHALL be
  preserved, the exact staged generation SHALL be recoverable from the
  backup, and a subsequent settled apply SHALL preserve the File bytes

#### Scenario: The removal cannot be safely published

- **GIVEN** an ambiguous owner or storage identity, changed retained
  records, unrelated stage work, a drifted ordinal or service preimage,
  or an unsupported dependent reference requiring conversion
- **WHEN** the staged removal is planned for File publication
- **THEN** the tool SHALL refuse before changing the staged File image,
  application records or existing backup
