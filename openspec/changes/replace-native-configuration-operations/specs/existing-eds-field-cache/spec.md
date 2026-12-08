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
