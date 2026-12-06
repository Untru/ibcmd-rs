## ADDED Requirements

### Requirement: Main File restructuring reads genuine extension adoption facts

Before admitting a main-configuration structural transition, the File backend
SHALL read every registered extension's reachable active image and any staged
image through the descriptor holding the publication lock. It SHALL validate the
registry envelope, namespaced staging records, manifest references, content
digests and descriptor adoption identities using shared portable protocol rules.
It SHALL NOT assume that a registered extension adopts nothing when its image
cannot be read completely.

#### Scenario: An independent registered extension does not block a main change

- **GIVEN** complete readable registered extension images and idle extension state
- **WHEN** none of their adopted objects matches the changed main object by the shared identity rules
- **THEN** the extension context admits the main transition
- **AND** the extension registry, images and extension-owned tables remain unchanged

#### Scenario: An adopted main object remains protected

- **WHEN** an active or staged extension image adopts the changed main object by object UUID, extended UUID or name
- **THEN** the shared structural gate refuses the main transition and identifies the extension and image
- **AND** source and previous backup remain unchanged

#### Scenario: Incomplete or prepared state does not become empty adoption facts

- **WHEN** registry identities are ambiguous, an image or referenced content is missing or corrupt, a descriptor is unreadable, or extension schema/registry preparation is pending
- **THEN** the main transition refuses before publication
- **AND** no fallback to an empty adoption list or platform executable occurs

#### Scenario: Reading context does not apply an extension

- **WHEN** adoption facts are read for main-configuration admission
- **THEN** no extension image, registry or schema generation is published
- **AND** this capability does not claim extension apply support

#### Scenario: Valid large images are not bounded by exporter allocation policy

- **GIVEN** a complete valid manifest and highly compressible referenced bodies
- **WHEN** File reads extension facts for main-configuration admission
- **THEN** manifest cardinality is checked against actual input fields and bodies are verified as complete streams
- **AND** no fixed image size, entry count or compression-ratio ceiling is inherited from StorageImage or SQL staging
- **AND** cancellation interrupts streaming verification without publishing state
