## ADDED Requirements

### Requirement: Offline configuration-file source export

`infobase config export --file=<configuration.cf> <directory>` (including `-f`)
SHALL export a self-contained ordinary configuration CF using the own offline
archive reader and source writer. The selected XML platform profile SHALL
match the existing offline export selector. The command SHALL not open a data
base or launch a platform process. The measured File-context spelling may
include `--db-path` and `--data` without accessing the context.

#### Scenario: Complete ordinary configuration archive

- **GIVEN** a valid self-contained CF and a new or empty output directory
- **WHEN** the user requests file export for 8.3.27 or 8.5.1
- **THEN** the complete source tree and ConfigDumpInfo SHALL be published only
  after strict source receipt validation, and the input SHALL remain unchanged

#### Scenario: Unclassified input or conflicting route

- **GIVEN** an invalid or incomplete archive, a nonempty output directory, or
  database/extension/incremental/archive-output options outside this route
- **WHEN** the user requests file export
- **THEN** the command SHALL refuse before publishing a source tree and SHALL
  preserve the input and any existing destination
