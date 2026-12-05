## ADDED Requirements

### Requirement: Publish measured additive changes to an extension-owned type

The updater SHALL preserve the identity of an extension-owned defined type while adding a base catalogue member when each storage and event dependency can be validated for the selected platform.

#### Scenario: A stored reference and a registration event use two retained types

- **GIVEN** a retained register with an existing multi-type dimension and a subscription whose source uses a separate retained object type
- **WHEN** the reference and object of the same base catalogue are added to those types
- **THEN** existing values remain accessible, the register accepts the new reference and the subscription observes the new catalogue object after activation

### Requirement: Publish additions that adopt base descriptors

The updater SHALL resolve a new adopted descriptor to the active main configuration and include any measured storage or service changes in the same publication transaction.

#### Scenario: An extension adopts metadata and adds its own fields

- **GIVEN** matching base descriptors and a verified mapping for an added persistent field
- **WHEN** the extension update is staged and published
- **THEN** inherited fields use the expected mapping, the added field is usable, and prior data remains accessible

#### Scenario: A dependency lacks a proven mapping

- **GIVEN** a proposed adoption or type addition with an ambiguous identity or unsupported dependency
- **WHEN** staging is requested
- **THEN** the updater reports the affected descriptor and leaves both the staged and active images untouched
