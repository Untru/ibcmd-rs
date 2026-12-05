## ADDED Requirements

### Requirement: Safe inherited form updates

An extension overlay SHALL apply an evidenced change to an inherited base-form snapshot while preserving the complete requested extension form and the unrelated native information needed for its operation.

#### Scenario: An inherited event or command changes

- **GIVEN** a supported adopted form with an inherited snapshot and complete main-configuration context
- **WHEN** the snapshot is updated with a supported event or command change
- **THEN** re-export reproduces the requested inherited and extension form and retains unrelated event bindings and native data.

#### Scenario: Unknown inherited form layout

- **GIVEN** an unsupported, ambiguous or incompletely reproducible inherited form layout
- **WHEN** the overlay is requested
- **THEN** it is rejected without publishing a file or staging database changes.
