## ADDED Requirements

### Requirement: Complete explicit property controls

The property pilot SHALL offer a mode that checks the complete P0 control
inventory of #1437 on all three pinned profiles and reports results by group.

#### Scenario: All controls match

- **GIVEN** the pinned saved configurations and an approved executable digest
- **WHEN** all explicit updates, full creation controls and saved XML match
- **THEN** report 48 catalog updates, 24 module updates, 3 comment updates, 33 new CF, 33 new File and 256 reference XML matches
- **AND** keep omissions and empty-element probes outside these totals

#### Scenario: Missing or divergent evidence

- **GIVEN** a completed pilot report with a changed, refused, missing or duplicate P0 control
- **WHEN** the complete check evaluates it
- **THEN** indicate failure and identify the affected group or case
- **AND** preserve the measured observations without claiming a full pass

#### Scenario: Partial invocation

- **GIVEN** a single build filter
- **WHEN** complete checking is requested
- **THEN** refuse before running the binary or creating a report
