## ADDED Requirements

### Requirement: Bounded measured own repair of an interrupted first publication

The local main `infobase config repair` route SHALL perform no native
platform operation. For a genuinely settled ordinary configuration it
SHALL be a no-op, even when a metadata descriptor is absent; it SHALL NOT
discard or apply a valid preparation. The measured default, `--commit`,
`--rollback`, and `--fix-metadata` combinations have the same result in
the admitted settled and pre-removal first-publication states.

For File, a status-200 first publication with complete physical `.new`
copies, the original schema and exactly the declared, intended empty NG
relations or the complete exact generated records of a declared ordinary
Enumeration SHALL remove only those relations and restore idle schema markers
atomically, retaining the preparation and all unrelated rows. Subsequent
own apply SHALL resume from the complete verified first stage, not treat
the prepublication copies as a published configuration. Unknown service
markers, malformed protocols, dynamic state, other populated pending relations,
unrepresented prospective services and later generation statuses SHALL
refuse before any write.

#### Scenario: A measured settled ordinary state

- **GIVEN** the valid physical ordinary preimage and settled schema, including a stage or an absent application descriptor
- **WHEN** any admitted repair mode is requested
- **THEN** repair SHALL preserve the whole preimage without a new persistent change.

#### Scenario: Interrupted first File publication before removal of old relations

- **GIVEN** complete physical prepublication copies of a represented first preparation, and the original core catalog and exact empty pending NG definitions
- **WHEN** repair is requested in the measured status-200 state
- **THEN** repair SHALL atomically remove only the proved pending tables and restore the original idle schema state
- **AND** the retained preparation SHALL be publishable by the own first executor, and repeated repair SHALL be a no-op.

#### Scenario: Interrupted ordinary first File Enumeration preparation

- **GIVEN** the same complete first-generation proof, including the exact planned ordinary Enumeration logical and physical definition and its complete descriptor-derived generated records
- **WHEN** status-200 recovery observes a populated pending Enumeration relation
- **THEN** repair SHALL require the full measured index definition, the exact verified live index key census under the held descriptor and a complete exact typed multiset of generated reference and ordinal cells independently derived from the retained preparation
- **AND** it SHALL discard only that proved pending generation, preserving the retained preparation and all unrelated state, so subsequent own first apply recreates the same complete generated records
- **AND** extra, missing (within a populated relation), changed, duplicated or unclassified record cells, differing indexes or non-Enumeration populated relations SHALL refuse without modifying the preimage or its existing backup.

#### Scenario: Interrupted ordinary first File publication with empty external-source declarations

- **GIVEN** the complete held first prepublication copies, the measured core and a first-stage plan for ordinary empty external-source declarations on an exact supported profile
- **WHEN** repair or continuation encounters prospective Files owner records and vector
- **THEN** each owner name SHALL bind a canonical declared owner and the exact staged generation, each row SHALL have the measured complete single-part header and initial clock, and the entire owner census and packed bytes SHALL equal the independently planned registry, including the full vector
- **AND** status-200 rollback SHALL require the declared initial parameter relation to be empty with its complete expected physical index inventory, roll back only the proved pending relations and idle markers, and preserve all stored temporary Files rows and preparation
- **AND** status-100 repair SHALL leave the entire preimage unchanged, and own first apply SHALL prove the same inventory before publishing the planned final registry and fresh mobile generation
- **AND** missing or extra owner records, alternate clocks, aliases, different bytes, nonempty parameter rows, an unmeasured metadata cohort or an incomplete relation inventory SHALL refuse before a persistent write.

#### Scenario: Interrupted first publication with predefined ScheduledJob records

- **GIVEN** the same exact first-generation proof on either supported profile and a planned ordinary ScheduledJob table with its exact descriptor- and stage-derived predefined instance record
- **WHEN** status-200 recovery encounters the pending ScheduledJob relation (empty early phase or populated with its exact predefined seed row and verified index census)
- **THEN** repair SHALL verify exact physical table definition, full index census, and exact cell-by-cell ownership of the generated predefined row (including generated ID, metadata ID, text fields, flags, counters, empty parameters, and canonical V8 activation stream)
- **AND** it SHALL remove only the proved pending generation and preserve the complete stage for resumption
- **AND** any text drift (`Description`, `JobKey`, `UserName`), binary drift (`ID`, `MetadataID`, `Parameters`, `ActivationCondition`), scalar/count drift, extra row, or unexpected row in a non-predefined ScheduledJob relation SHALL refuse before modifying the preimage or backup.

#### Scenario: Recovery cannot be proved

- **GIVEN** inconsistent copies, unknown or unrepresented populated pending relations, unclassified recovery or dynamic markers, or an interrupted SQL generation outside the proved executor scope
- **WHEN** repair is requested
- **THEN** repair SHALL refuse without changing the preimage or its prior backup.

#### Scenario: Early PostgreSQL first publication with empty pending relations

- **GIVEN** an explicit supported platform, the exact measured empty core schema and name book, complete physical first copies, a represented prospective mobile record (and, if present, the exact prospective DBNames and per-object SI records), and the exact empty declared initial tables without a configuration-generated seed cohort or EDS
- **WHEN** repair is requested before any old-relation removal
- **THEN** a single held transaction SHALL remove only the independently proven pending relations and reset the idle schema markers, retaining every other physical row and relation
- **AND** own first apply SHALL prove the retained stage and core under the same publication locks before resuming, and repair after completion SHALL be a no-op.

#### Scenario: Captured first PostgreSQL enumeration preparation

- **GIVEN** the same exact first-generation proof and a planned ordinary Enumeration relation with descriptor-derived generated records
- **WHEN** recovery encounters the measured early empty relation, or the late relation containing its complete exact generated record multiset and verified prospective DBNames/SI
- **THEN** repair SHALL discard only the verified pending generation and preserve the complete stage for resumption
- **AND** an unexpected row, partially or wholly missing generated set, absent planned seed relation, unsupported seed cohort, unmeasured column or catalog property SHALL refuse before the persistent generation is changed.
- **AND** only the measured populated 8.5.1 Enumeration reference-storage variation SHALL be admitted.

#### Scenario: Aborted own SQL Server first publication

- **GIVEN** an ordinary prepared stage on either exact measured SQL Server profile, before any own publication
- **WHEN** the own first-publication transaction aborts before COMMIT, including after successful DDL, generated-record DML and postcondition checks
- **THEN** the complete staged preimage and physical relation census SHALL remain unchanged, with no durable pending generation
- **AND** settled repair SHALL be a no-op, subsequent own apply SHALL publish the retained stage, and repeated apply and repair SHALL preserve the resulting schema and data.

Settled SQL no-op support SHALL certify the held complete core storage and
transaction completion. The bounded PostgreSQL first-publication extension
and own SQL Server rollback do not claim recovery of durable legacy SQL
Server pending generations, other populated seed cohorts, SQL EDS handling,
later File/SQL phases or full #884 acceptance.
