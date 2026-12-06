## ADDED Requirements

### Requirement: Export one settled active named PostgreSQL extension without the platform

The command `infobase config export --extension=<name>` targeting PostgreSQL
SHALL read the exact selected active local CAS graph and the base metadata
reference graph through one certified read-only snapshot. It SHALL emit a
complete ordinary extension source tree, including ConfigDumpInfo, in the
observed 8.3.27 or 8.5.1 dialect, retaining exact stored content identities.

#### Scenario: Complete named extension export

- **GIVEN** an ordinary settled local active extension with a complete selected CAS and base descriptor inventory
- **WHEN** the command exports that extension to an absent or empty owned destination
- **THEN** the complete source tree matches the existing extension conversion contract after the single snapshot completes
- **AND** no database data or settings are modified or platform executable invoked.

#### Scenario: Refusal before output publication

- **GIVEN** a missing or ambiguous selected root, prepared or unclassified state, incomplete payload or base inventory, inconsistent dialect or transaction receipt, incomplete conversion, or changed destination identity
- **WHEN** the named export is requested
- **THEN** it refuses the operation without publishing a partial source tree or overwriting another destination.
