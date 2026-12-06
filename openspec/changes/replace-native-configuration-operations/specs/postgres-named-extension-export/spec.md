## ADDED Requirements

### Requirement: Protected own named PostgreSQL extension export

The system SHALL export the selected local extension source on PostgreSQL
using the shared CAS and XML codecs without a platform executable. It SHALL
bind identity, complete selected graph and base-reference metadata to one
protected read-only database generation and never publish an incomplete tree.

#### Scenario: Settled supported extension

- **GIVEN** a settled local ordinary PostgreSQL registry and a fully valid
  active extension graph on an observed runtime profile
- **WHEN** the user requests a named full extension export to an absent or
  empty destination
- **THEN** the own tool reads only the selected graph and bound base metadata
- **AND** publishes the complete source tree without modifying the database

#### Scenario: Invalid or unclassified input

- **GIVEN** a missing or ambiguous name, corrupt graph or part, filtered or
  incompatible relation, unclassified preparation, incomplete source writer,
  or an occupied or linked destination
- **WHEN** the user requests an export
- **THEN** the tool reports the specific refusal before publishing an output
- **AND** leaves the database and existing destination unchanged
