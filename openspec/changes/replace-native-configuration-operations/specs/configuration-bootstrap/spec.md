## ADDED Requirements

### Requirement: Generate first-configuration service state

First application SHALL produce a backend-independent plan containing the
configuration's schema and required service information for the measured
ordinary Language, CommonModule, simple Catalog and Document scope. It SHALL represent
an empty active configuration explicitly, without an invented previous
generation. The executor SHALL publish configuration, schema and service
changes as one verified operation without invoking native ibcmd.

#### Scenario: Initial language and common module

- **GIVEN** an empty active configuration and a complete admitted stage with a language and a common module
- **WHEN** the first-configuration plan is built
- **THEN** it creates the sixteen native service-information rows and a version entry for each
- **AND** it initializes MobileVersions.dat with the planned generation
- **AND** both platform profiles reproduce the independently measured cache semantics

#### Scenario: Initial catalogs and documents

- **GIVEN** a complete staged configuration containing admitted Catalog and Document objects
- **WHEN** initial schema and caches are generated
- **THEN** all objects of each family are traversed together, without an incremental one-object-per-kind limit
- **AND** physical tables, DBNames and all affected service rows are generated using the shared models
- **AND** initial maps use their complete measured insertion history and do not require a fabricated old neighbour
- **AND** either supported profile reproduces its independently measured native schema and cache results

#### Scenario: Physical metadata needs additional generation

- **WHEN** a staged family needs physical tables or nonempty service-cache structures
- **THEN** its schema and service changes must be generated before publication
- **AND** an unimplemented family fails before any writes and remains incomplete acceptance work
- **AND** the executor cannot substitute configuration-row promotion for those changes

#### Scenario: Descriptor and identity scope

- **GIVEN** a first stage with an unclassified signature, nested metadata, malformed descriptor or DBNames/DBSchema delimiters, aliased metadata/generated UUID, duplicate case-insensitive qualified metadata name or unresolved non-main schema state
- **WHEN** the shared first plan validates its inputs
- **THEN** it refuses before returning a publication plan
- **AND** the source preimage is unchanged and no platform security, licensing or identity state is created or rewritten

#### Scenario: Unrelated service and application state

- **GIVEN** a valid ordinary first stage with existing unrelated service rows
- **WHEN** the backend-independent planner prepares the promotion and derived service updates
- **THEN** no unrelated service payload, row header or schema entry is overwritten
- **AND** an executor must separately bind actual application and extension preimages before publication
- **AND** no missing physical context is interpreted as authorization to publish

#### Scenario: Malformed configuration service row

- **WHEN** version or versions is malformed, compressed framing is incomplete, counts or UUIDs are invalid, or the version conflicts with the descriptor or selected platform
- **THEN** the initial plan fails before schema or service publication
- **AND** unknown feature IDs and unclassified inventory entries cannot be published
- **AND** absent optional module bodies remain admissible when their ordinary initial inventory is consistent

#### Scenario: Invalid physical descriptor projection

- **WHEN** a declared physical descriptor has an unknown owner tag, a stored UUID mismatch or no complete physical plan
- **THEN** metadata-model admission rejects it before publication
- **AND** positional slot projections alone cannot authorize it
- **AND** declared Catalog and Document object/manager modules use existing asset routes and preserve their payloads

### Requirement: Preserve platform-owned housekeeping explicitly

The portable plan SHALL distinguish generated configuration service state
from preserved platform licensing and instance housekeeping. It SHALL NOT
copy or fabricate signed licensing records or machine identities from an
oracle. Declared module payloads that do not affect these caches SHALL be
preserved without re-encoding, including protected modules.

#### Scenario: Licensing bytes appear only in the reference

- **WHEN** a native reference creates opaque licensing or host-identity state
- **THEN** the portable plan explicitly reports that state as preserved
- **AND** application usability is verified separately from licensing-byte equality

#### Scenario: An unclassified staged row appears

- **WHEN** a row is neither an admitted descriptor, a required service row nor a declared asset of an admitted owner
- **THEN** bootstrap fails before publication instead of silently promoting that row
