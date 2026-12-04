## ADDED Requirements

### Requirement: Resolve form declarations from effective adopted properties

The extension reader SHALL resolve declarations used by a borrowed form from the extended object and the extension's explicitly controlled properties, paired by stored identity.

#### Scenario: Uncontrolled catalogue properties

- **GIVEN** an adopted catalogue with uncontrolled code and description lengths and a base catalogue declaring both fields
- **WHEN** a borrowed form binds those fields
- **THEN** export preserves their named bindings rather than inventing physical paths from placeholder values

#### Scenario: A controlled property

- **GIVEN** an adopted catalogue with an explicitly controlled property
- **WHEN** effective declarations are constructed
- **THEN** the controlled value is used for that property while uncontrolled values come from the base object

#### Scenario: Dynamic list over an adopted catalogue

- **GIVEN** a borrowed form with a dynamic list over an adopted catalogue and fields declared by its extended object
- **WHEN** its field bindings are resolved
- **THEN** the reader includes the effective base and extension field declarations using stored object identities and preserves valid field bindings
- **AND** it refuses ambiguous or unreadable declarations instead of marking existing fields as unresolved

### Requirement: Refuse ambiguous base context

The reader SHALL NOT infer an adopted object's identity or declaration from its name when the base context is missing or ambiguous.

#### Scenario: Missing base object identity

- **GIVEN** a borrowed form whose base object cannot be uniquely resolved
- **WHEN** accurate interpretation requires that object
- **THEN** the operation refuses before publishing rather than silently guessing a binding
