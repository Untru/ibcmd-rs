## ADDED Requirements

### Requirement: First publication of declared base scheduled jobs

A first publication on a measured profile SHALL allocate the declared
base-configuration ScheduledJob tables and generate predefined instances
from their complete compiled descriptors. The same typed plan SHALL drive
the File, PostgreSQL and SQL Server publication adapters.

#### Scenario: Publish declared ordinary and predefined jobs

- **GIVEN** an uninitialized infobase with a complete stage containing scheduled jobs whose method owners and descriptor properties are represented by the compiler
- **WHEN** first configuration publication is requested
- **THEN** the own publisher SHALL create each measured job table, leave ordinary jobs empty and create the measured initial record for each predefined job
- **AND** the complete default activation stream, method-derived metadata identity, description, key, flags, counters and all remaining typed cells SHALL roundtrip without changing unrelated storage.

#### Scenario: Recover a proved first publication

- **GIVEN** an own first publication with a held recovery artifact
- **WHEN** recovery validates the exact initial job contents and schema
- **THEN** recovery SHALL remove the publication's own created tables and recover the original stage
- **AND** it SHALL refuse before mutation if any protected initial value or definition differs.
