## ADDED Requirements

### Requirement: Selected existing modules are staged independently
The command SHALL use the target's held ordinary active configuration, bind the
selected source owner to the existing stored owner, compile supported selected
files, and publish only the resulting delta and service rows after verification.

#### Scenario: Selected module and no automatic apply
- **WHEN** a selected existing module is imported from a sparse directory
- **THEN** the selected body and owner and required service rows are staged
- **AND** the active configuration and unrelated rows are unchanged

#### Scenario: Missing partial selection or a refused change
- **WHEN** all selected files are missing under `--partial`, or a change is refused
- **THEN** the existing stage and active state remain unchanged
