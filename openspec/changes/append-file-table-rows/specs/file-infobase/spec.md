## ADDED Requirements

### Requirement: Append general table rows atomically

The write session SHALL insert rows into an existing supported general table
without materializing old blob values or rebuilding unaffected index subtrees.
It SHALL publish all mutations together under the existing recovery protocol.

#### Scenario: Index growth and slot reuse

- **GIVEN** an indexed table with free records and blob blocks
- **WHEN** incoming keys overflow leaves and branches
- **THEN** the writer reuses free space, updates links and child maxima and grows the root as needed
- **AND** every index reaches all live records in key and record order.

#### Scenario: Duplicate key or unknown layout

- **GIVEN** multiple mutations in one session
- **WHEN** an append repeats a unique key already stored or in its batch, or encounters an unsupported layout
- **THEN** the session refuses publication and preserves the original and its backup.

### Requirement: Measured colon weight

Ordinary indexed text SHALL encode a colon with primary bytes 08 5B in ru_RU and en_US.

#### Scenario: Reference names

- **GIVEN** either measured locale
- **WHEN** a row contains the indexed text `main:head`
- **THEN** the colon contributes the measured bytes and other unmeasured characters remain refused.
