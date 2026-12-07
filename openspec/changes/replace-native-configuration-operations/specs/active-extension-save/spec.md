## ADDED Requirements

### Requirement: Save the settled local named extension without the platform

The command `infobase config save --extension=<name> [--db] <file>` SHALL
capture a complete settled local active extension from a single protected
File, PostgreSQL or SQL Server read snapshot. It SHALL retain the original
packed configinfo and each reachable packed CAS body, independently validating
identity, part framing, digest and the measured source format. The command
SHALL write a checked CFE container without modifying the source infobase or
invoking the native platform.

#### Scenario: Complete active image

- **GIVEN** an admitted settled local extension on either supported storage profile
- **WHEN** the named save command runs with or without `--db`
- **THEN** the CFE has each manifest logical entry and exact original packed payload, including shared content addresses
- **AND** the source is unchanged, and both forms of selection give the same graph

#### Scenario: Incomplete or unclassified image

- **GIVEN** a missing or ambiguous registry root, prepared or unfinished state, inconsistent physical part, malformed manifest or digest, unknown format or incompatible requested dialect
- **WHEN** a named extension save is requested
- **THEN** it refuses before publishing an output file or changing the source.

#### Scenario: Publication custody and cancellation

- **GIVEN** an existing output, cancellation before publication, or changed output parent/temporary file identity
- **WHEN** the checked CFE writer prepares the new file
- **THEN** it does not replace an existing file or delete an unowned replacement
- **AND** once exclusive publication commits, any unresolved temporary cleanup is explicitly distinguished from precommit refusal.
