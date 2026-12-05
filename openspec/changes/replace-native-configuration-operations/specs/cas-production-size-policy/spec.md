## ADDED Requirements

### Requirement: Normal CAS operations use actual input sizes

The normal CAS export and extension staging routes SHALL NOT reject a valid
configuration solely because an implementation ceiling for payload size,
manifest size, opaque identity size, entry count, aggregate logical names,
retained image size, registry report size or generated SQL size is exceeded.
Explicitly selected caller resource policies MAY remain available separately.
Normal routes SHALL NOT implicitly select those bounded policies.

#### Scenario: A valid graph exceeds a former aggregate or entry ceiling

- **GIVEN** a complete valid CAS graph whose actual data exceeds a former
  implementation byte or entry-count ceiling
- **WHEN** a normal export or staging operation reads or constructs it
- **THEN** the operation validates the actual complete graph without applying
  that former ceiling
- **AND** allocation or representability failure is reported as a resource
  error without publishing partial output or staging rows.

#### Scenario: A large staging plan generates a large SQL script

- **GIVEN** a valid stage plan whose exact SQL representation exceeds the
  former script-size ceiling
- **WHEN** the normal staging route renders and executes the plan
- **THEN** checked sizing and fallible allocation replace fixed script ceilings
- **AND** the registry preconditions, namespace isolation, transactional writes
  and exact postconditions remain required.

### Requirement: Removing resource ceilings preserves protocol validation

CAS operations SHALL preserve complete SHA and DEFLATE validation, exact input
termination, actual manifest cardinality, unique names and references, valid
text and identifiers, cancellation, checked arithmetic and actual physical
field and wire bounds. A physical bound SHALL come from its named owner rather
than being inferred from an implementation transport buffer or a sample.

#### Scenario: The input exceeds an old ceiling and contains trailing data

- **GIVEN** a graph or manifest beyond a former ceiling with malformed framing,
  a bad hash, a missing reference, a duplicate or trailing compressed input
- **WHEN** the normal operation validates it
- **THEN** the malformed input is refused before publication.

#### Scenario: Cancellation occurs during a large operation

- **GIVEN** a valid large graph or stage plan
- **WHEN** cancellation is requested during hashing, decoding or rendering
- **THEN** the operation stops and preserves the existing output, source and
  recovery state.

#### Scenario: A real storage field cannot represent an otherwise valid name

- **GIVEN** a staged name exceeding the actual owned physical field bound
- **WHEN** the normal route prepares its physical records
- **THEN** the operation refuses that representation before publication
- **AND** removal of implementation ceilings does not weaken that field check.
