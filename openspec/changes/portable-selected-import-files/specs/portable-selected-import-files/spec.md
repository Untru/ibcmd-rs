## ADDED Requirements

### Requirement: Selected existing modules are staged independently
The command SHALL use the target's held ordinary active configuration, bind the
selected source owner to the existing stored owner, compile supported selected
files, and publish only the resulting delta and service rows after verification.

#### Scenario: Selected module and no automatic apply
- **WHEN** a selected existing module is imported from a sparse directory
- **THEN** the selected body and owner and required service rows are staged
- **AND** the active configuration and unrelated rows are unchanged

#### Scenario: Guarded PostgreSQL stage commit
- **WHEN** the same selected input is staged on ordinary PostgreSQL
- **THEN** the backend authorizes and locks its existing core relations on one transaction
- **AND** only the exact empty ConfigSave receives verified selected rows and a complete postimage check before confirmed COMMIT

#### Scenario: Wrong PostgreSQL receipt or postimage
- **WHEN** COPY completion, inserted row headers or transaction completion differ from the expected result
- **THEN** the command SHALL fail and SHALL NOT report a successful stage

#### Scenario: Missing partial selection or a refused change
- **WHEN** all selected files are missing under `--partial`, or a change is refused
- **THEN** the existing stage and active state remain unchanged
