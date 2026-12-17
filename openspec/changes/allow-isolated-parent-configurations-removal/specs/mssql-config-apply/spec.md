## ADDED Requirements

### Requirement: Isolated no-supplier marker removal
The 8.3.27 SQL Server apply SHALL account for an isolated physical removal
of the no-supplier ParentConfigurations record of the retained configuration.

#### Scenario: Full CF replacement without the marker
- **GIVEN** unchanged configuration records and a versions map losing only the module group no-supplier marker
- **WHEN** the stage lists that physical row alone for deletion
- **THEN** the plan SHALL remove that row through the guarded deletion path

#### Scenario: Unproven body
- **GIVEN** an unrelated owner, supplier payload or additional unexplained deletion
- **WHEN** apply evaluates the list
- **THEN** this rule SHALL refuse it before writing

#### Scenario: An independently supported catalog edit
- **GIVEN** the same deletion with a single changed catalog descriptor
- **WHEN** the ordinary structural gate checks the catalog
- **THEN** the marker rule SHALL account only for the marker and leave the catalog decision to that gate
