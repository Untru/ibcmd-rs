## ADDED Requirements

### Requirement: Mixed Scalar and Reference Types in Constant XML

The Constant XML codec SHALL read and write combinations of primitive types and bare references on the XML 2.20 and 2.21 profiles. It SHALL preserve scalar order and repeated bare references. A qualifier group SHALL belong to exactly one scalar of its corresponding kind. The renderer SHALL place all scalar elements first, followed by the present Number, String and Date qualifier groups in that order.

#### Scenario: Write a mixed Constant type declaration

- **GIVEN** a Constant with a direct reference, Boolean, String, Number and DateTime in its typed model
- **WHEN** the codec edits and exports its Type element
- **THEN** the scalar sequence is unchanged and the three qualifier groups follow in the specified order
- **AND** reading the output restores the exact typed model

#### Scenario: Refuse ambiguous type qualifiers or a mixed external type identity

- **GIVEN** duplicate or unmatched qualifier groups, a missing required qualifier, or an external TypeId mixed with another type
- **WHEN** the codec validates the Constant Type
- **THEN** it refuses the declaration
