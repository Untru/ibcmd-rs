## ADDED Requirements

### Requirement: Publish the measured inverse of a retained PostgreSQL EDS Table Field append

On PostgreSQL targets with exact profile 8.3.27.2214 or 8.5.1.1529, the tool SHALL apply the isolated removal of the measured trailing nullable String Field of a retained ExternalDataSource Table. It SHALL validate the complete held configuration and stage and use the existing typed Field-removal projection in one transaction.

#### Scenario: Restore the earlier EDS field inventory

- **GIVEN** a retained ExternalDataSource Table containing the measured trailing nullable String Field and an isolated ConfigSave stage removing that field
- **WHEN** the caller applies the stage with ibcmd-rs
- **THEN** the tool SHALL publish the staged descriptor and rederive Registry, XDTO, the affected EDB owner and owner vector from the held state
- **AND** the physical relation inventory, unrelated exact storage and user data SHALL be preserved
- **AND** repeating apply without a new stage SHALL preserve the settled state

#### Scenario: Leave unbound stages unchanged

- **GIVEN** an unsupported field change, a reference to the removed identity, an unrelated stage deletion, physical drift or an incomplete configuration inventory
- **WHEN** the caller applies that stage
- **THEN** the tool SHALL refuse without changing the held database
