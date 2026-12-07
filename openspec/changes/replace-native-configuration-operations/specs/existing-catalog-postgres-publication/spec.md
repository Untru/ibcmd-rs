## ADDED Requirements

### Requirement: Existing ordinary Catalog additive PostgreSQL publication

PostgreSQL apply SHALL consume the shared protected ordinary existing
Catalog additive bounded scalar string plan on the measured 8.3.27.2214
and 8.5.1.1529 profiles, without a native executable.

#### Scenario: Populated ordinary catalog receives an unindexed string

- **GIVEN** a complete verified stage adding one bounded own string to an existing ordinary Catalog with retained application rows and a held complete physical preimage
- **WHEN** PostgreSQL publishes the typed new physical generation and the shared configuration/schema/service postimage in one transaction
- **THEN** every prior application value except the measured new physical row-version state SHALL survive, the added string SHALL be empty, the new table and index/type identities and renewed row xmin SHALL obey the measured generation transition, unrelated physical data SHALL remain unchanged, and repeat SHALL be read-only

#### Scenario: Failure or unrepresented transition

- **GIVEN** unsupported structural work, unexpected physical/census/catalog behavior (including any logical publication), occupied names, stale source, or a failure before commit
- **WHEN** PostgreSQL attempts the publication
- **THEN** it SHALL refuse or roll back without a mixed configuration, schema or application generation and SHALL preserve the original physical row and relation identities

#### Scenario: Checked retained generation recovery and finalization

- **GIVEN** a committed admitted publication with its bound original physical generation and complete recovery artifact
- **WHEN** the operator requests recovery or finalization
- **THEN** exact original restoration SHALL require the unchanged sealed public and retained identities/data; finalization SHALL remove only the verified retained generation without changing public data, including ordinary later DML; missing, unbound or altered retained state, later metadata stages and conflicting subsequent structural work SHALL refuse

#### Scenario: Later ordinary metadata publication while an original is retained

- **GIVEN** an unresolved retained Catalog generation or an exact generated namespace with an absent/unrecognized marker
- **WHEN** a later nonempty main metadata apply attempts publication, including a module/template-only stage
- **THEN** it SHALL refuse without changing the held stage, active configuration, application/retained state or artifact; a separately reset stage may restore the settled preimage for exact recovery/finalization

The process/transaction recovery contract requires the sealed files and
resident original to remain available. Lost artifacts SHALL refuse; universal
host-crash/power-loss durability is not asserted.

The admitted slice does not claim additional attribute types, an empty
affected table, arbitrary legacy interrupted phases or multi-generation
successor publication.
