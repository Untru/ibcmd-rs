## ADDED Requirements

### Requirement: Whole-source removal of one retained Catalog text template body

SQL Server whole-configuration import and ordinary apply SHALL remove the
body of a retained Catalog TextDocument template when the complete source
tree omits that body and retains the Catalog and Template descriptors
unchanged. The plan SHALL bind the previous body, both retained descriptor
identities, their unique membership relation, and the exact versions
inventory. Publication SHALL preserve both descriptors, unrelated
configuration rows, Registry membership, application data and schema. Apply
SHALL preserve the previous body in its rollback artifact.

#### Scenario: Omit a retained Catalog text template body

- **GIVEN** an ordinary settled SQL Server infobase on 8.3.27.2214 or 8.5.1.1529, with one declared Catalog TextDocument template whose stored body is present
- **WHEN** a whole XML import omits only the corresponding Template.txt and the resulting stage is applied
- **THEN** the stage SHALL remove only that body and the apply SHALL consume the stage, preserve retained metadata and data, and export sources without the body
- **AND** a repeated ordinary apply SHALL leave the database and rollback artifact unchanged.

#### Scenario: Refuse unbound template body deletion

- **GIVEN** a missing or ambiguous retained descriptor, an incompatible body asset, an inconsistent versions inventory, or a dynamic update
- **WHEN** the source or apply stage is submitted as a retained template body deletion
- **THEN** the operation SHALL refuse without durably changing its starting state.
