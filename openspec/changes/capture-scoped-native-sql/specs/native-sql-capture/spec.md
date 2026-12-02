## ADDED Requirements

### Requirement: Secure existing capture authentication
Capture connections SHALL require encryption and certificate validation by
default. An existing SQL login SHALL use a named password environment variable
through SqlCredential without exposing its password in arguments or connection
strings.

#### Scenario: Existing local self-signed endpoint
- **GIVEN** an authorized existing SQL login and local self-signed certificate
- **WHEN** capture explicitly enables certificate trust
- **THEN** the connection remains encrypted and uses the supplied existing login
- **AND** no account, permission or server security setting is changed

#### Scenario: Missing SQL password
- **GIVEN** a SQL login and a missing password environment variable
- **WHEN** a capture connection is prepared
- **THEN** it refuses locally before connecting or creating an XE session

### Requirement: Task-scoped native event capture
Shared-server native capture SHALL select only the task database or explicitly
identified native client process and retain its raw XEL/XML/TSV artifacts on the
configured task storage.

#### Scenario: New infobase on a shared server
- **GIVEN** a held native process and a separately labelled disposable SQL database
- **WHEN** process-scoped capture starts before releasing password stdin
- **THEN** only that native client's events are selected across database contexts
- **AND** actual session/PID/phase coverage is verified before acceptance

#### Scenario: Ambiguous scope or failed stop
- **GIVEN** conflicting scope options or an unconfirmed stopped XE session
- **WHEN** capture completeness is evaluated
- **THEN** it refuses the unsupported scope or declares the capture incomplete

### Requirement: Complete physical service-row evidence
Strict snapshots SHALL retain complete typed physical service-row values,
per-part headers and full binary hashes/blobs within explicit checked budgets.

#### Scenario: A later part header changes without changing its payload
- **GIVEN** a multipart file whose non-first part header changes
- **WHEN** strict before/after snapshots are compared
- **THEN** that exact physical change is retained and cannot disappear in joined summaries

#### Scenario: Missing payload or skipped rows
- **GIVEN** an exceeded budget, skipped rows or unavailable required payload
- **WHEN** strict capture evidence is evaluated
- **THEN** it is incomplete and cannot be accepted from exit code zero alone
