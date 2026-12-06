## ADDED Requirements

### Requirement: Selected existing scalar CommonTemplate body copy

The own selected-file import and ordinary apply SHALL admit only complete,
already retained configuration-owned TextDocument and BinaryData template
body transitions with exact owner/type/body and version-inventory binding.
The typed scalar codec SHALL verify the prior and next stored payload,
including the exact measured zero-byte binary envelope.

The bounded implementation covers File and PostgreSQL selected import and
apply; SQL Server selected import and actual apply acceptance remain
separate. No new generic SQL Server capability is granted by this requirement.

#### Scenario: Existing selected scalar body edit

- **GIVEN** an ordinary applied configuration and explicitly supported target profile, empty stage, unchanged retained CommonTemplate descriptor and existing scalar body
- **WHEN** only its represented body source file is selected
- **THEN** the held stage SHALL contain the exact typed body, unchanged owner descriptor and ordinary generation service rows
- **AND** own apply SHALL preserve unrelated rows and application schema/data, publish the exact stage and consume it; repeated empty-stage apply SHALL be a no-op.

#### Scenario: Unrepresented body or owner transition

- **GIVEN** a changed owner identity/type, missing prior body, descriptor edit, unmeasured template kind, invalid payload or dynamic/structural state
- **WHEN** a selected stage or ordinary publication is requested
- **THEN** the operation SHALL refuse before publishing any change and preserve the prior backup.

#### Scenario: Identical staged body in a mixed ordinary change

- **GIVEN** a real measured ordinary body edit and another staged CommonTemplate body with identical prior and next bytes
- **WHEN** the complete stage is judged for publication
- **THEN** the identical template SHALL still pass the exact retained owner, typed suffix, complete payload and version membership proof; invalid or unknown frames SHALL refuse the entire stage.
