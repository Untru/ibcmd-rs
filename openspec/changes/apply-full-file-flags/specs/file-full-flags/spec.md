## ADDED Requirements

### Requirement: Apply one measured File flag after full import

On 8.3.27.2214, 8.5.1.1150 and 8.5.1.1529 File apply SHALL publish a full
import changing only Catalog.CheckUnique, Catalog.Autonumbering or
CommonModule.ClientOrdinaryApplication on a retained object. It SHALL
preserve unrelated rows, application data and the storage layout.

#### Scenario: Change a flag and reverse it

- **GIVEN** an active configuration and an opposite value staged by full import
- **WHEN** the change is applied and the active configuration is saved with `--db`
- **THEN** the saved object keeps its UUID and contains the staged value
- **AND** applying the reverse change restores the original value
- **AND** each successful apply clears CONFIGSAVE and a repeat leaves the database and backup intact

#### Scenario: An unproved change

- **GIVEN** a mismatched owner, a deletion or a simultaneous unsupported edit
- **WHEN** File apply examines the stage
- **THEN** it refuses before modifying the database or backup and preserves the pending edits
