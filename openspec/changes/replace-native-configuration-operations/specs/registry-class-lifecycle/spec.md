## ADDED Requirements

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
