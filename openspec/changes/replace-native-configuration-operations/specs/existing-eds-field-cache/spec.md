## ADDED Requirements

### Requirement: Source-bound existing external-source table field cache projection

The planner SHALL derive the measured Registry, XDTO and EDB cache changes
for a verified appended field on an existing external-source Table using the
original allocated virtual relation and complete held service preimages.

#### Scenario: An existing external-source Table gains one measured field

- **GIVEN** a verified active and effective descriptor inventory for 8.3.27.2214 or 8.5.1.1529, a single appended nullable String field and the complete held original service state
- **WHEN** the read-only planner derives the cache transition
- **THEN** it preserves the existing virtual allocation and the order and bytes of unrelated records, and returns only the typed Registry and XDTO replacements and the verified affected EDB payloads

#### Scenario: An old field changes or the held service state is unproved

- **GIVEN** a removed or moved field, a duplicate identity, an unmeasured descriptor change, an ambiguous relation allocation or an incomplete or stale Registry, XDTO or EDB preimage
- **WHEN** the planner validates the transition
- **THEN** it SHALL refuse without returning a publishable cache transition or writing any data

#### Scenario: The projected cache state already agrees with the descriptors

- **GIVEN** the already applied verified descriptors and held cache rows
- **WHEN** the previously appended field is present unchanged in both descriptor inventories
- **THEN** the read-only planner returns no cache replacement and retains the complete verified affected EDB payloads

### Requirement: Selected source intake for an existing external-source Table

The source intake SHALL compile exactly one selected Table descriptor against the retained graph of the declared owner for either measured platform profile. It SHALL return a compiled row only for one authored, nullable String field appended after the complete retained field list.

#### Scenario: The selected descriptor adds one field to the retained Table

- **GIVEN** the exact canonical Table path, its matching XML dialect and the complete active descriptor inventory of the declared external source
- **WHEN** the selected XML appends one new nullable String field
- **THEN** intake verifies both the full XML and the complete retained descriptor, and returns just the owning Table row with every previous token preserved

#### Scenario: The changed descriptor is unbound or outside the measured append

- **GIVEN** a different owner, path or dialect, a changed prior field or parent property, an aliased identity or an unrepresented new field
- **WHEN** intake verifies the source against the retained configuration
- **THEN** intake refuses without returning a replacement row or writing any data

#### Scenario: The selected Table already contains the authored field

- **GIVEN** a complete selected descriptor identical to the retained Table projection
- **WHEN** intake validates it against the retained graph
- **THEN** intake returns no row replacement

### Requirement: Atomic File publication of a selected external-source Table field

The File backend SHALL stage a supported one-file Table change only after proving that the held ordinary generation admits the corresponding publication on exact build 8.3.27.2214 or 8.5.1.1529. Apply SHALL bind the same stage, table ownership, configuration generation, cache preimages and complete File snapshot before atomically publishing the Table and its service state.

#### Scenario: Stage and apply one measured field

- **GIVEN** an applied ordinary File configuration, an empty stage, the exact target build and a supported selected Table field append
- **WHEN** selected import prepares the stage and File apply revalidates its complete preimages
- **THEN** the new Table descriptor, Registry, XDTO, EDB and service epoch are published atomically, the stage is cleared and the prior database is backed up

#### Scenario: Stage or publication contains an unsupported change

- **GIVEN** an ambiguous build, a prior stage, mixed edits, stale or incomplete service state, or another change outside the measured Table append
- **WHEN** selected import or File apply validates the held source and storage
- **THEN** the operation refuses before publishing any replacement

#### Scenario: Repeating the selected import and apply

- **GIVEN** the already published Table matches the selected XML
- **WHEN** the same import and apply run again
- **THEN** both leave the File image byte-identical and create no additional backup
