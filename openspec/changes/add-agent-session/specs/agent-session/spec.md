## ADDED Requirements

### Requirement: Persistent operator-bound agent

The utility SHALL support multiple ordered, versioned JSON-RPC operations over standard input/output in one process. The operator SHALL bind a fixed non-mask database profile and explicit roots before communication begins. It SHALL NOT listen on a network port or dispatch arbitrary CLI commands.

#### Scenario: Repeated read operations

- **GIVEN** a configured offline or admitted SQL/file database and existing operator-owned roots
- **WHEN** a client initializes the agent and issues tree, status, read or export requests sequentially
- **THEN** the requests use one session-owned configuration inventory and bounded cache, checking the generation before reuse
- **AND** replies use the existing JSON-RPC framing, errors, progress and shutdown contract.

#### Scenario: Client cannot change the binding

- **GIVEN** an initialized bound agent
- **WHEN** a request supplies alternate settings, credentials, database or host paths, or names an unsupported method
- **THEN** the request fails before executing an operation or accessing the alternate target
- **AND** a later valid request uses the original binding.

### Requirement: Publication safety

The agent SHALL default to read-only database operations. Database staging and apply SHALL reuse the existing admission checks; writes SHALL require the fixed binding's operator opt-in and explicit per-request confirmation. The agent SHALL invalidate its session and pending plans after an attempted publication, preserving existing recovery artifacts and refusing unsupported native fallbacks.

#### Scenario: Write refused by default

- **GIVEN** a read-only binding, offline rows, or absent confirmation
- **WHEN** a client requests database staging or apply
- **THEN** the request fails before database publication and does not launch a native tool.

#### Scenario: Confirmed admitted operation

- **GIVEN** an explicitly writable fixed binding and a supported operation with required preflight
- **WHEN** the operator confirms staging or own apply
- **THEN** the shared operation performs its existing checks and publication
- **AND** any subsequent read reopens the fixed configuration rather than using a stale generation.

#### Scenario: Unsafe root

- **GIVEN** an operator-bound folder containing a symlink, junction or non-regular entry, or overlapping source and output roots
- **WHEN** an operation would use the unsafe tree
- **THEN** the agent refuses the operation rather than following the link or overwriting another bound root.
