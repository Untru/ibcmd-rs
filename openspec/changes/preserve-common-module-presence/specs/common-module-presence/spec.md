## ADDED Requirements

### Requirement: Preserve ordinary module input presence

The reader SHALL distinguish absent, explicit false and explicit true for
CommonModule.ClientOrdinaryApplication before resolving defaults.

#### Scenario: Explicit reset

- **GIVEN** a complete module with either Server value and a stored true flag
- **WHEN** a replacement or selected descriptor import supplies false
- **THEN** the same UUID has a false bit and the module body is unchanged

#### Scenario: Missing flag in a replacement

- **GIVEN** an ordinary module with either stored flag
- **WHEN** a replacement CF load or selected File import omits the flag
- **THEN** the existing refusal is retained and no change is published

### Requirement: Keep projection separate from input

The writer SHALL resolve the stored bit separately from deciding whether a
tag is emitted, retaining existing schema defaults and output conventions.

#### Scenario: Compact EDT and full Designer XML

- **GIVEN** an omitted EDT flag with matching false defaults or explicit false
- **WHEN** projecting the module
- **THEN** EDT omits the tag, Designer XML emits false and the source IR retains its original presence

#### Scenario: New CF without the tag

- **GIVEN** Designer XML without the flag
- **WHEN** encoding a new base-free CF descriptor
- **THEN** the existing schema fallback supplies the bit and CF readback represents it as present
