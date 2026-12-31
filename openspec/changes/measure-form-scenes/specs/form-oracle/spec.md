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
SHALL vary only the property under test. A control form SHALL be valid for the
combination of properties it declares: a key field and a key type only inside a
manual query without a main table, and a table that names no field when a probe
changes which fields the list offers.

#### Scenario: Control carries the property

- **GIVEN** a property the platform may omit at its default
- **WHEN** the probes of that feature are built
- **THEN** the control form already contains the property and each probe changes its value

#### Scenario: Two records in one form

- **GIVEN** a control form that declares a list attribute and a table bound to it
- **WHEN** a probe is located in the stored body
- **THEN** only the element the case measures carries the name the locator matches
- **AND** the other element carries a different name

#### Scenario: Unproven shape

- **GIVEN** a property shape the repository proves only in one form
- **WHEN** the probe is built
- **THEN** the case is marked as a candidate and carries one alternative

#### Scenario: Enumeration domain

- **GIVEN** an enumeration domain the collector has not loaded
- **WHEN** the scene's probes are built
- **THEN** the domain is declared from repository-proven literals with its source
- **AND** an installed or previously measured domain is kept

### Requirement: Property bags

The collector SHALL read a stored property bag by its pair keys and SHALL
recognize a bag by its own structure — a declared count followed by that many
key/value pairs, every value a typed list, and the key a string (a named bag)
or an ascending integer (a numbered bag) — never by the feature that stores
it. A named bag is its own list and starts at member 1; a numbered bag starts
at any member of a record and the record goes on behind it.

#### Scenario: Inserted pair of a named bag

- **GIVEN** a control body and a probe body whose named bag differs by one inserted pair
- **WHEN** the pair is measured
- **THEN** the report names the bag and the inserted key with the wires of its value
- **AND** no region and no position of another pair is reported

#### Scenario: Changed value of a numbered bag

- **GIVEN** a table whose inline numbered bag holds a different value for one key
- **WHEN** the pair is measured
- **THEN** the report carries the bag path (empty for the record itself), the
  member holding the count, the key and the two wires

#### Scenario: Change behind a grown bag

- **GIVEN** a numbered bag that gained a pair and a record member behind it that changed
- **WHEN** the pair is measured
- **THEN** the added key and the later member are reported at their own places
- **AND** no region covers the shift the new pair caused

#### Scenario: Two candidates

- **GIVEN** a control body and a probe body where two numbered bags both explain the change
- **WHEN** the pair is measured
- **THEN** the case is `Uncertain`, not a guess

#### Scenario: A list that only looks like a bag

- **GIVEN** a list whose count, keys or values do not form a bag
- **WHEN** the pair is measured
- **THEN** it is read by position as before

#### Scenario: Number to property

- **GIVEN** measured pairs of a numbered bag, each moved by one feature
- **WHEN** the report is built
- **THEN** `bagKeyFeatures` links every measured key of a host with its feature
- **AND** a key no measured probe moved is not linked

#### Scenario: Positional record of a stage 1 case

- **GIVEN** a stage 1 case, whose record is read by position
- **WHEN** the report is built
- **THEN** its record is the one the committed reference data holds, byte for byte

#### Scenario: Finished collection rebuilt

- **GIVEN** a work directory collected with a scene
- **WHEN** its report is built or reconstructed
- **THEN** the bag result comes from the stored bodies
- **AND** no native process runs

### Requirement: Stored documents

The collector SHALL decode a value that frames an XML document, SHALL compare
the documents as trees and SHALL publish the changed elements as structures.

#### Scenario: Changed element

- **GIVEN** two values that frame documents differing in one element
- **WHEN** the pair is measured
- **THEN** the report names the path of that element and carries both structures
- **AND** it carries neither the document text nor the base64 that holds it

#### Scenario: Unknown header

- **GIVEN** bytes in front of the document that the collector does not decode
- **WHEN** the pair is measured
- **THEN** the bytes are reported as a header with their length and their hex
- **AND** they are not interpreted

#### Scenario: Document inside a region

- **GIVEN** a region of a record that holds a stored document as a bare member
- **WHEN** the pair is measured
- **THEN** the document's bytes are replaced by a digest in the container values
- **AND** the elements that differ are published as structures, never as base64

#### Scenario: Document compared by position

- **GIVEN** two documents of one shape, whose tokens differ and whose lists do not
- **WHEN** the pair is measured
- **THEN** the change carries a digest instead of the token
- **AND** the elements that differ are published as structures, never as base64

#### Scenario: Document on one side only

- **GIVEN** a control that frames no document and a probe that frames one
- **WHEN** the pair is measured
- **THEN** the document's elements are published with the other side empty
- **AND** the report carries neither the document text nor the base64 that holds it

### Requirement: Scene evidence

A scene SHALL reuse the stage 1 collection, archive, reconstruction and report,
and its report SHALL name the scene it belongs to. `merge-scenes` SHALL join
the scene reports into one report per build and SHALL refuse a repeated scene
or a missing one of `dynamic-list`, `forms`, `commands` and `values`. The
`extension` scene, whose forms are adopted by a configuration extension, SHALL
be optional. `merge-scenes` SHALL also refuse a scene report that does not hold
exactly one record for every declared feature and host of that scene.

#### Scenario: Export rewrites the value

- **GIVEN** an export that returns a different value inside the element that carries the property
- **WHEN** the pair is measured
- **THEN** the difference is reported as a normalized value, not as a slot

#### Scenario: Scene collection built

- **GIVEN** a work directory collected with a scene
- **WHEN** the report is built
- **THEN** the report holds only the scene's records and names the scene in its path base
- **AND** the committed reference data is not touched

#### Scenario: Scene report over a foreign report

- **GIVEN** an output directory holding a stage 1 report, another scene's report or its manifest
- **WHEN** a report is built into it, alone or together with a collection of another scene
- **THEN** the build refuses before anything is written
- **AND** a repeated build of the same scene into its own directory still works

#### Scenario: Missing or repeated host record

- **GIVEN** a scene report where a declared host of a feature is missing or another host stands there twice
- **WHEN** the scene reports are merged
- **THEN** the merge refuses and names the feature and the host

#### Scenario: Unsupported command

- **GIVEN** a work directory collected with a scene
- **WHEN** verification or event extension is requested
- **THEN** the collector refuses before running a native process

### Requirement: Verdict for an unmeasured property

The plan SHALL give every Form.xcore feature either a scene or one of three
verdicts, and SHALL use the verdict name for both `account` and `status`:
`not_stored` (the body has no place for the property's own value; a holder may
keep its members in their own cells), `derived` (the platform computes the
value from other data of the form; XML cannot set it, and a place may be
published) and `no_xml` (the native import ignores the tag and the native
export never writes it, so XML cannot carry the property). A row whose verdict
differs by build SHALL be published with that build's verdict. An account
outside the known set, including an account nested under a per-build verdict,
SHALL fail the plan.

The only features without a verdict are the four `*.type` features, whose type
is the name of the host element, and the rows the `extension` scene declares.
Without that scene those six rows stay `not_probed` and are not published.

Only the combined plan SHALL replace the rows stage 1 left without an account;
a single-scene plan keeps the rows it published before.

#### Scenario: Combined plan

- **GIVEN** the plan of every scene together
- **WHEN** it is generated
- **THEN** no feature has the account `transient` or `not_probed`, except the four `*.type` features and the rows the `extension` scene declares
- **AND** an account outside the known set fails the plan

#### Scenario: Verdict differs by build

- **GIVEN** a feature measured differently on two supported builds
- **WHEN** the scene reports are merged
- **THEN** each build's report carries that build's verdict
- **AND** a `derived` row may carry the place of the value it is computed from
