## ADDED Requirements

### Requirement: Explain missing properties and values by group

The analyser SHALL retain original counts for each build and package, separate
properties from scalar values, and distinguish observed, admissible but missing,
inapplicable with a reason, and unknown applicability.

#### Scenario: Exact profile evidence

- **GIVEN** an extension witness in a separate measured fixture on 8.3.27.2214
- **WHEN** that key is missing from the extension corpus
- **THEN** its candidate carries the evidence source and all directly witnessed
  ownership roles of the declaring object, each with a source. This cannot
  establish applicability on 8.5.1.1150 or in an ordinary configuration.

#### Scenario: Ownership and uncertainty

- **GIVEN** an extension with an adopted descriptor and own metadata
- **WHEN** its XML observations match the report
- **THEN** the analyser distinguishes their direct witnesses, scopes exclusions
  to the corresponding role and leaves unsupported deductions unknown.

#### Scenario: Candidate order

- **GIVEN** measured examples and synthetic controls for forms and registers
- **WHEN** the analyser orders the missing witnesses
- **THEN** measured examples precede investigation targets, and combinations
  do not count as additional properties or scalar values.

### Requirement: Preserve the inventory guard

The analyser SHALL refuse contradictory evidence and loss of baseline
observations before publishing results.

#### Scenario: A prior witness disappears or a forbidden example appears

- **GIVEN** a report missing a recorded witness or claiming an inapplicable case
- **WHEN** the analyser runs
- **THEN** it fails with the offending group or key and writes no result.
