## ADDED Requirements

### Requirement: An identity-preserving source rename retains the original native entry

Ordinary main Configuration source compilation SHALL distinguish a renamed
top-level descriptor with a verified retained UUID from an object deletion
and creation. The compiler SHALL bind original and edited descriptor paths
and the family, preserve unchanged mapped bodies and generations, compile
changed files against their original physical identities, and verify the
complete affected tree including obsolete paths before publishing a stage
or CF. A genuine addition or removal SHALL retain its own semantics.

#### Scenario: An existing role is renamed without changing its permissions

- **GIVEN** a base-bound source for a Role with a populated Rights body
- **WHEN** its descriptor and root membership name move, keeping its UUID
- **THEN** the produced stage SHALL retain the descriptor identity and exact unchanged Rights bytes
- **AND** the old source path SHALL not be exported and no deletion of the retained UUID SHALL be recorded
- **AND** active configuration and unrelated application state SHALL remain unchanged while staging

#### Scenario: An alleged move cannot be uniquely bound

- **GIVEN** conflicting descriptor identities or a mismatched native family
- **WHEN** source compilation attempts to bind the moved descriptor
- **THEN** it SHALL refuse before publishing rather than silently dropping, duplicating, or reassigning a body.

### Requirement: Configuration default role references remain coherent

Ordinary main Configuration source compilation SHALL preserve the ordered
default Role identities in the native reference list and its redundant
first-Role identity, resolving every reference against the unique declared
Role membership of the same edited tree. The source-stage compiler SHALL
support changes to the list, including clearing the list, without changing
unrelated stored properties. Unknown, duplicated or dangling identities and
unrecognized stored list envelopes SHALL be refused before publication.

#### Scenario: A source changes its ordered default roles

- **GIVEN** a measured Configuration property tuple and declared Role descriptors
- **WHEN** a source import adds, reorders or clears its default roles
- **THEN** both native fields SHALL represent the exact ordered source list
- **AND** all unrelated native properties SHALL retain their values
- **AND** this preparation SHALL NOT itself change active security assignments

#### Scenario: A default Role reference has no unique declared target

- **GIVEN** a duplicated role, a non-Role target or an absent root membership
- **WHEN** the edited default role list is compiled
- **THEN** compilation SHALL fail before publishing the prepared image

### Requirement: Publish the first attribute class without native apply

The shared S1 registry writer SHALL support adding the first own attribute
of a catalog or document when its class is absent from the active registry
and the existing child placement rules determine its position. It SHALL
derive the resulting class list from first use in the complete registry
traversal, remap every affected record kind, and preserve all other record
bytes. It SHALL NOT append a class while leaving later record kinds stale.
It SHALL reject ambiguous child placement, invalid class bindings and
unreferenced class entries before returning a publication plan.

#### Scenario: The first catalog attribute precedes a later root family

- **GIVEN** a valid registry with an empty catalog and a later document
- **WHEN** the first catalog attribute is added by the typed S1 decision
- **THEN** its class appears at first use in traversal order
- **AND** the later document record still resolves to its original class
- **AND** every unrelated name, synonym, flag and parent remains unchanged

#### Scenario: No new class is required

- **GIVEN** the attribute class already exists in the registry
- **WHEN** S1 adds an attribute using existing anchors
- **THEN** the existing class list and unrelated record bytes remain intact

#### Scenario: Placement cannot be established

- **GIVEN** an owner has child groups but their ordering with the new class
  cannot be established by the measured placement rules
- **WHEN** its first attribute is planned
- **THEN** the writer refuses before producing mutations
- **AND** it does not invent an order or invoke native tools
