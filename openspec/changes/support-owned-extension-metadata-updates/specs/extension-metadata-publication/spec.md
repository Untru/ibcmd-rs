## ADDED Requirements

### Requirement: Publish measured additive changes to an extension-owned type

The updater SHALL preserve the identity of an extension-owned defined type while adding a base catalogue member when each storage and event dependency can be validated for the selected platform.

#### Scenario: A stored reference and a registration event use two retained types

- **GIVEN** a retained register with an existing multi-type dimension and a subscription whose source uses a separate retained object type
- **WHEN** the reference and object of the same base catalogue are added to those types
- **THEN** existing values remain accessible, the register accepts the new reference and the subscription observes the new catalogue object after activation

### Requirement: Preserve catalogue registration when an exchange plan adds a member

The updater SHALL migrate an existing base catalogue queue and publish its new routing atomically when the catalogue becomes a member of a retained extension-owned exchange plan with a verified queue layout.

#### Scenario: A catalogue with queued records is added to the plan

- **GIVEN** a populated catalogue queue with measured fields and keys and a proven registration mapping for the selected extension
- **WHEN** the membership update is activated
- **THEN** the routed table contains the original rows and accepts registrations through the updated plan

### Requirement: Publish additions that adopt base descriptors

The updater SHALL resolve a new adopted descriptor to the active main configuration and include any measured storage or service changes in the same publication transaction.

#### Scenario: An extension first adopts a catalogue or enumeration without adding data

- **GIVEN** a matching active base descriptor and a childless adoption with inherited storage and no property overrides
- **WHEN** the extension update is published
- **THEN** the extension service identity map records the adopted and base identities in both directions
- **AND** the publication leaves the schema, data, and DBNames allocations unchanged, including when the extension has no DBNames namespace

#### Scenario: The identity map already contains metadata references

- **GIVEN** a native identity map with its ordered, counted metadata reference list and empty later sections
- **WHEN** the updater adds a childless catalogue or enumeration adoption
- **THEN** it adds the new pair in both identity directions and preserves the existing type and metadata reference lists in their original order
- **AND** duplicate identifiers, a conflicting new pair, or nonempty unmeasured sections cause a refusal before staging

#### Scenario: A new field refers to a previously adopted catalogue or enumeration

- **GIVEN** an adopted descriptor with inherited storage and a matching pair in the active extension identity map
- **WHEN** the updater plans the new field's physical schema
- **THEN** the adopted reference type resolves to the base object's allocated table by identity
- **AND** an unpublished or mismatched identity cannot establish that reference

#### Scenario: New fields and their childless adoptions arrive together

- **GIVEN** a supported new data object referring to new childless catalogue or enumeration adoptions in the same update
- **WHEN** the updater stages and activates the extension
- **THEN** it resolves the reference tables using the verified base identities
- **AND** the identity map, any new namespace, the new physical tables, and the active extension root are published atomically
- **AND** the adopted objects retain their existing base tables without new allocations
- **AND** a conflict with an existing physical table or a disagreement between the base cache and DBNames is rejected before staging

#### Scenario: A retained code-only extension first allocates physical storage

- **GIVEN** the extension's DBNames and DBNamesVersion rows are both absent and the new objects use a supported storage layout
- **WHEN** the extension update is published on the measured platform profile
- **THEN** the allocator uses the shared counter and creates both namespace rows in the same transaction as the new tables
- **AND** a missing half of an existing namespace causes a refusal before staging
- **AND** active metadata and service identities must establish that the selected extension has no previously allocated storage

#### Scenario: An extension adopts metadata and adds its own fields

- **GIVEN** matching base descriptors and a verified mapping for an added persistent field
- **WHEN** the extension update is staged and published
- **THEN** inherited fields use the expected mapping, the added field is usable, and prior data remains accessible

#### Scenario: A dependency lacks a proven mapping

- **GIVEN** a proposed adoption or type addition with an ambiguous identity or unsupported dependency
- **WHEN** staging is requested
- **THEN** the updater reports the affected descriptor and leaves both the staged and active images untouched
