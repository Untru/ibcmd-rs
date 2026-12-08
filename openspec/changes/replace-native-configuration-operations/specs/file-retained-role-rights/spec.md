## ADDED Requirements

### Requirement: Existing File Role Rights Publication

The tool SHALL publish a selected edit of an existing ordinary Role Rights body under the File writer lock when a complete typed owner, stage and security census match the held image. Each edit SHALL preserve the Role and ordered default-role identities, security and application records, and the stage's unrelated configuration. The Rights body membership stays present to present.

#### Scenario: Edit Rights of a Role with assignments

- **GIVEN** a File infobase with a retained Role and its existing Rights body
- **WHEN** the tool applies a complete selected Rights edit
- **THEN** the mapped Rights body receives the staged version and the existing user assignments and unrelated data remain byte-preserved
- **AND** the staged image is available for recovery and a second apply with an empty stage leaves the active file unchanged

#### Scenario: Refuse an unbound Role or incomplete security census

- **GIVEN** a stage that changes Role identity, membership, default roles, the Role Rights default policy, or an additional unrelated body, or a source with an incomplete measured security census
- **WHEN** the tool evaluates the selected Rights stage
- **THEN** the existing File transition is refused before any publication
