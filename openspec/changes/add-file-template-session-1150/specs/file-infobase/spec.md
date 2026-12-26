## ADDED Requirements
### Requirement: File text template publication on build 8.5.1.1150
The File backend SHALL publish a changed existing CommonTemplate TextDocument with a consistent owner and body version pair.
#### Scenario: Existing body edit
- **GIVEN** a published configuration and an unchanged retained text descriptor
- **WHEN** a selected CLI import, full compiled edit or editor plan stages changed text
- **THEN** both versions advance and the active text remains unchanged until apply
- **AND** after apply the exported text and new client sessions read the new text and repeat apply leaves the configuration unchanged.
#### Scenario: Wrong descriptor
- **GIVEN** an existing text body
- **WHEN** the selected CLI input declares a different type
- **THEN** staging SHALL fail without changing the database or backup.
