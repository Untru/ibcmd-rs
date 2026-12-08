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

### Requirement: Optional Rights Body of an Existing File Role

The tool SHALL publish the addition or removal of exactly one optional Rights body belonging to a declared existing Role under the File writer lock, using the measured ordinary Rights defaults. The stage SHALL preserve the owner descriptor, root and ordered default Roles, unrelated version identities, security records and application data. The complete body and version membership delta SHALL identify the selected Rights asset. A removal SHALL name only that physical body in the deletion marker.

#### Scenario: Remove and restore the Rights body of a Role with assignments

- **GIVEN** a File infobase with an existing Role, its optional Rights body and a complete measured security census
- **WHEN** the tool imports and applies the omission of that Rights source and then imports and applies its restoration
- **THEN** only the Rights body identity leaves and returns to the configuration inventory
- **AND** ordinary authenticated users keep their assignments and observe the effective Rights of the current body state
- **AND** each apply preserves the staged image for recovery and the settled repeat leaves the file unchanged

#### Scenario: Refuse an unbound optional Rights stage

- **GIVEN** an optional Rights stage for an undeclared or changed owner, an unrelated version or body change, a mismatched deletion marker, or an incomplete security census
- **WHEN** the tool evaluates the stage
- **THEN** the File image remains unchanged and the tool reports the refusal
