## ADDED Requirements

### Requirement: Checked compiler failures remain typed and terminal

An explicit Source operation SHALL retain the original resource or interruption
cause through identity, graph, asset, family, patch and bootstrap adapters. A
latched interruption in a checked writer SHALL terminate the write instead of
being represented as a retryable interruption. Empty checked operations SHALL
check cancellation at entry and completion.

#### Scenario: Persistent cancellation during a container write

- **GIVEN** a valid ModuleText compile and a callback that remains cancelled
  after the first container write begins
- **WHEN** the checked writer invokes that callback
- **THEN** compilation terminates promptly with the original typed cause
- **AND** no partial outcome is published or retried indefinitely

#### Scenario: Allocation failure during Source identity projection

- **GIVEN** an already validated canonical graph and an allocation failure in
  its identity, generated-type, kind or inventory ownership
- **WHEN** an explicit Source compiler projects that graph
- **THEN** it returns a typed resource error without aborting the process
- **AND** UUIDs, lexical inventory order and bounded compatibility are preserved

#### Scenario: Checked compressor output allocation fails

- **GIVEN** a valid tiny Source root or bootstrap compile and one controlled
  allocation failure in the existing DEFLATE output sink
- **WHEN** the sink reports IO OutOfMemory from its checked reservation
- **THEN** the public compiler retains a typed allocation cause and bootstrap
  reports resource_exhausted
- **AND** cancellation and other IO failures retain their existing distinctions

#### Scenario: External contained root resolves its physical main identity

- **GIVEN** an EPF or ERF whose contained root UUID differs from its main UUID
- **WHEN** either bounded or Source graph lookup requests the contained root
- **THEN** it resolves the physical main entry and validates the original owner
- **AND** owned form and suffixed entries keep their own existing identities

#### Scenario: Empty patch cancellation

- **GIVEN** an empty valid patch or empty owned-entry inventory
- **WHEN** cancellation is reported at entry or at the final check
- **THEN** construction, digest, preflight and consuming output return the
  original interruption rather than success

### Requirement: Source compiler operations explicitly propagate resource policy

Normal source compiler and overlay operations SHALL explicitly propagate the
owned source-operation policy across their input, payload, patch, graph and
materialization boundaries. They SHALL NOT silently select compatibility byte,
entry-count or expansion quotas. Explicitly selected bounded library and serde
contracts SHALL remain separate and retain their declared behavior.

#### Scenario: A supported byte-only source exceeds a former dispatcher quota

- **GIVEN** supported compiler axes, a valid target and a complete source whose
  actual byte size exceeds the former implementation ceiling
- **WHEN** a source operation compiles the request
- **THEN** it uses the existing writer and checked fallible resource accounting
- **AND** a later patch or image constructor does not reapply that same quota.

#### Scenario: A valid overlay or graph exceeds a former cardinality quota

- **GIVEN** complete valid source requests or graph identities beyond the former
  implementation target-count ceiling
- **WHEN** a source operation builds its patch and graph
- **THEN** it preserves every target, complete inventory and specified order
- **AND** actual allocation or representability failures are reported explicitly.

#### Scenario: A caller deliberately selects a bounded compatibility operation

- **GIVEN** an existing explicitly bounded constructor, decode or serde contract
- **WHEN** a caller selects that contract
- **THEN** its declared resource policy and validation behavior remain available
- **AND** the policy is not inferred from source data or a native profile.

### Requirement: Resource policy preserves source and native invariants

A source-operation resource policy SHALL preserve UTF-8/text invariants,
identity, provenance, namespace, multipart consistency, native profile/encoding
admission, exact stream validation, target collision and source binding checks.
Native representation bounds SHALL remain in their named owners. Unclassified
suffix, codec or profile rules SHALL NOT be relaxed as resource-policy changes.

#### Scenario: A large source has a duplicate or conflicting destination

- **GIVEN** an otherwise large source operation with duplicate targets,
  conflicting multipart counts or an invalid dependency
- **WHEN** it builds or consumes the patch
- **THEN** the same semantic conflict is refused before publication
- **AND** source, previous output and recovery state remain unchanged.

#### Scenario: Allocation failure or cancellation interrupts a source operation

- **GIVEN** a valid source operation using owned buffers and checked indexes
- **WHEN** allocation cannot be satisfied or cancellation is requested
- **THEN** the operation reports a resource/interruption error
- **AND** it does not publish a partial output or replace a previous backup.

#### Scenario: A native field cannot represent an otherwise valid value

- **GIVEN** a logical source value exceeding an actual native field/address bound
- **WHEN** the backend or container writer validates the target representation
- **THEN** its named representation rule is applied before publication
- **AND** an unrelated neutral-model quota is not substituted for that rule.
