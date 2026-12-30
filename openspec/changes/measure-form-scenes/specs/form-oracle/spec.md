## ADDED Requirements

### Requirement: Scene declaration

The planner SHALL offer a scene as a named set of features, hosts and probes,
and SHALL measure a scene feature only inside the metadata objects and the
control form the scene declares.

#### Scenario: Scene selected

- **GIVEN** a scene named on the command line
- **WHEN** the plan is generated
- **THEN** the scene's features carry the scene's host, XML tag and shape evidence
- **AND** every other feature keeps its stage 1 disposition

#### Scenario: Scene not selected

- **GIVEN** no scene named on the command line
- **WHEN** the plan and the probes are generated
- **THEN** the case names and the input XML are the stage 1 ones, byte for byte

### Requirement: Scene metadata

A scene SHALL add its metadata objects to the probe configuration before the
native import and SHALL refuse a configuration that already declares one.

#### Scenario: Repeated attempt

- **GIVEN** a configuration tree that already declares the scene's objects
- **WHEN** the metadata is written again
- **THEN** the collector fails before the native import

### Requirement: Scene probes

A scene SHALL probe each feature against one control form per feature and
SHALL vary only the property under test.

#### Scenario: Control carries the property

- **GIVEN** a property the platform may omit at its default
- **WHEN** the probes of that feature are built
- **THEN** the control form already contains the property and each probe changes its value

#### Scenario: Unproven shape

- **GIVEN** a property shape the repository proves only in one form
- **WHEN** the probe is built
- **THEN** the case is marked as a candidate and carries one alternative

#### Scenario: Enumeration domain

- **GIVEN** an enumeration domain the collector has not loaded
- **WHEN** the scene's probes are built
- **THEN** the domain is declared from repository-proven literals with its source
- **AND** an installed or previously measured domain is kept

### Requirement: Scene evidence

A scene SHALL reuse the stage 1 collection, archive, reconstruction and report,
and its report SHALL name the scene it belongs to.

#### Scenario: Export rewrites the value

- **GIVEN** an export that returns a different value inside the element that carries the property
- **WHEN** the pair is measured
- **THEN** the difference is reported as a normalized value, not as a slot

#### Scenario: Scene collection built

- **GIVEN** a work directory collected with a scene
- **WHEN** the report is built
- **THEN** the report holds only the scene's records and names the scene in its path base
- **AND** the committed reference data is not touched

#### Scenario: Unsupported command

- **GIVEN** a work directory collected with a scene
- **WHEN** verification or event extension is requested
- **THEN** the collector refuses before running a native process
