## ADDED Requirements

### Requirement: Ordinary CF load validates and stages the complete main archive

`infobase config load <file.cf>` SHALL use the checked normal Source policy
on File, PostgreSQL and MSSQL. Container ownership, format, complete raw
DEFLATE payloads and complete physical archive inventory SHALL remain
validated. Checked resource accounting and cooperative cancellation SHALL
replace arbitrary valid-source size and compression-ratio quotas. Existing
bounded research interfaces SHALL retain their bounded semantics.

The database staging boundary SHALL convert a complete measured ordinary
CF versions envelope into the strict complete database inventory. Counted
row identities and the archive generation SHALL be retained; missing
embedded root/version identities SHALL use the measured zero identity,
the versions identity SHALL be fresh, and the uncounted suffix of a
recognized native prefix SHALL receive zero identities. Every other packed archive
row SHALL remain unchanged. An archived removal list SHALL be discarded in
favor of the list for the actual destination. Unknown or incomplete formats,
invalid row ownership, inconsistent counts, duplicate names, unreadable
payloads or interruption SHALL prevent publication. Newly generated database
versions maps SHALL retain strict count validation; existing native database
counted-prefix maps use their separate measured reader with full physical
inventory and service owner proof.

#### Scenario: Complete native and own archives

- **GIVEN** a complete ordinary main configuration CF for a measured profile
- **WHEN** the standalone config load operates without native tools
- **THEN** the stage contains every packed non-service row unchanged and the
  correctly converted complete versions inventory
- **AND** the shared export reads its complete effective metadata tree

#### Scenario: Measured two-pair deficit in a native CF

- **GIVEN** a complete ordinary archive whose declared versions count is two
  below its serialized pair count and whose embedded service identities are absent
- **WHEN** the database load stages it
- **THEN** the two unconsumed serialized rows receive zero identities and
  the packed row content stays unchanged
- **AND** the generated database map has its precise complete pair count

#### Scenario: One uncounted primary body in a complete descriptor inventory

- **GIVEN** a native CF with the generation first, sorted canonical UUID
  descriptors and optional immediately following primary bodies, distinct
  nonzero version identities and no embedded service identities
- **AND** the last pair is the sole uncounted pair and belongs to the
  immediately preceding descriptor
- **WHEN** physical inventory validation succeeds before database load
- **THEN** the trailing body receives a zero version identity, while the
  counted identities and all ordinary packed rows are preserved
- **AND** an orphan body, unknown suffix, uncounted descriptor, duplicate
  identity or incomplete inventory still prevents publication

#### Scenario: Valid large or highly compressed source

- **GIVEN** a complete archive with a valid body exceeding a research decoder's
  compression-ratio or aggregate size quota
- **WHEN** the ordinary database loader verifies it
- **THEN** it must be accepted subject to actual resource availability and
  checked representable storage sizes
- **AND** truncated streams, trailing bytes, cancellation and allocation
  failures are explicit errors before any new stage is published

#### Scenario: Archive proof does not bind the physical inventory

- **GIVEN** a malformed or unclassified archive, missing service row or
  inconsistent physical version-map inventory
- **WHEN** config load validates it
- **THEN** the existing configuration, stage and backup are unchanged and
  no native or alternative backend operation is invoked

#### Scenario: Unfinished or dynamic archive state

- **GIVEN** a CF containing an unfinished-operation row, dynamic marker
  or alias, or noncanonical case spelling of the archived removal marker,
  even if its versions entry matches the physical inventory
- **WHEN** ordinary database load validates the source
- **THEN** it refuses before staging and preserves the complete destination
  and prior backup.

#### Scenario: Cancellation or uncertain receipt at the actual stage publication

- **GIVEN** a complete prepared stage with a held destination preimage
- **WHEN** cancellation, physical postimage verification or an exact SQL
  transaction completion check fails during publication
- **THEN** the operation does not report a successful stage; a precommit
  refusal preserves the original stage and all retained data, and an
  uncertain commit receipt is not a claim of rollback.

#### Scenario: Unclassified target relation or active generation

- **GIVEN** a target with an unclassified core relation, changed physical
  identity, unfinished or dynamic active inventory, unresolved dynamic
  Params or unsettled schema publication
- **WHEN** ordinary database load admits the target preimage
- **THEN** it refuses before replacing the stage; a complete ordinary native
  counted-prefix active inventory with its mandatory identities remains
  admissible and its actual physical names define the removal roster.
