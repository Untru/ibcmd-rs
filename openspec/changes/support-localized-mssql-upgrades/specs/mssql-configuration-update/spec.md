## ADDED Requirements

### Requirement: Admit the verified EDT extension root layout

Extension import SHALL compare the native and EDT positions of an unchanged scalar ObjectBelonging as equivalent at the extension root. It SHALL preserve the meaning of every property and the order and membership of the root's child objects during round-trip verification.

#### Scenario: EDT output moves ObjectBelonging after extension purpose

- **GIVEN** a native extension root with ObjectBelonging first and an EDT root with the same scalar after ConfigurationExtensionPurpose
- **WHEN** the caller proposes an otherwise supported version change and a common-module addition
- **THEN** the root comparison accepts the layout difference and validates the proposed changes through the existing checks.

#### Scenario: The incoming root changes ownership or purpose

- **GIVEN** a native and an EDT root that differ in the ownership value or purpose
- **WHEN** the caller attempts to stage the extension
- **THEN** the comparison reports the changed property and the stage remains unmodified.
