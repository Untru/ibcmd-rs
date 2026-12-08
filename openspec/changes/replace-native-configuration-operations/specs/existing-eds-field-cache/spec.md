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

- **GIVEN** a removal outside the measured inverse, a moved field, a duplicate identity, an unmeasured descriptor change, an ambiguous relation allocation or an incomplete or stale Registry, XDTO or EDB preimage
- **WHEN** the planner validates the transition
- **THEN** it SHALL refuse without returning a publishable cache transition or writing any data

#### Scenario: The projected cache state already agrees with the descriptors

- **GIVEN** the already applied verified descriptors and held cache rows
- **WHEN** the previously appended field is present unchanged in both descriptor inventories
- **THEN** the read-only planner returns no cache replacement and retains the complete verified affected EDB payloads

### Requirement: Selected source intake for an existing external-source Table

The source intake SHALL compile exactly one selected Table descriptor against the retained graph of the declared owner for either measured platform profile. An append SHALL return a compiled row only for one authored, nullable String field after the complete retained field list. A removal SHALL satisfy the measured inverse below.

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

- **GIVEN** an ambiguous build, a prior stage, mixed edits, stale or incomplete service state, or another change outside the measured Table transition
- **WHEN** selected import or File apply validates the held source and storage
- **THEN** the operation refuses before publishing any replacement

#### Scenario: Repeating the selected import and apply

- **GIVEN** the already published Table matches the selected XML
- **WHEN** the same import and apply run again
- **THEN** both leave the File image byte-identical and create no additional backup

### Requirement: Inverse of one retained external-source Table field in File storage

On File 8.3.27.2214 and 8.5.1.1529, a selected Table update SHALL also admit
the removal of exactly one last, nullable String field when at least one
earlier field remains, the full retained peer state is unchanged and the
removed field is unreferenced in the effective descriptor inventory.

#### Scenario: A selected Table drops the last retained field

- **GIVEN** the exact selected Table and owner, the complete retained old descriptor and service state, and source preserving every token except the last measured field
- **WHEN** selected import stages the change and File apply revalidates it
- **THEN** File atomically removes the field descriptor, its unique Registry leaf and the corresponding typed XDTO and EDB material, preserves the physical schema and all unrelated data, clears the stage and backs up the held input image

#### Scenario: Removal would change another identity or held preimage

- **GIVEN** a moved, referenced, differently typed or ambiguously owned field, an unrepresented descriptor, multiple removals, or stale Registry, XDTO, EDB or File state
- **WHEN** selected import or File apply validates the inverse
- **THEN** the operation refuses before publishing a replacement or creating a backup
