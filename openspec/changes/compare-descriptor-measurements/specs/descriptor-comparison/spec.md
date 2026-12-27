## ADDED Requirements

### Requirement: Comparable descriptor measurements

The measurement tool SHALL report input revisions, the build profile, worker count, copies, raw samples and medians for each D1 case. It SHALL keep timing separate from instrumented observations.

#### Scenario: Matching cases
- **GIVEN** two revisions on the same machine with the same pinned inputs and build profile
- **WHEN** each case has at least three successful samples at each worker width
- **THEN** the comparison includes wall time, CPU and peak memory with explicit units and measurement boundaries

#### Scenario: Invalid series
- **GIVEN** missing input evidence, a failed process, incompatible cases or a mismatched worker count
- **WHEN** results are collected or compared
- **THEN** the tool refuses the measurement without writing a successful comparison or changing a baseline

### Requirement: One-pass evidence

The final comparison SHALL verify descriptor inventories and output bytes independently of elapsed time and SHALL identify unresolved model states and repeated parses.

#### Scenario: Different outputs
- **GIVEN** a changed inventory, output digest or a candidate with deferred resolution or extra parses
- **WHEN** the final comparison runs
- **THEN** it identifies the mismatch and refuses acceptance without updating reference data
