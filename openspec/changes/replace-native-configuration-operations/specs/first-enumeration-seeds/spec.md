## ADDED Requirements

### Requirement: Definition-bound initial enumeration records

The native-free first-publication planner SHALL admit the measured ordinary
Enumeration schema and properties on 8.3.27.2214 and 8.5.1.1529. All main
Reference, Document and Enum allocation SHALL precede member allocations.
The generated Enum relation SHALL carry its exact nonnullable reference
identity and numeric ordinal fields, primary identity and ordered unique
secondary index. Its generated records SHALL be typed reference bytes and
numeric descriptor-order ordinals, bound to the complete intended table
definition. Empty enumerations SHALL still create their relation and caches.
The same typed rows SHALL feed the File, PostgreSQL and MSSQL own first
executors, with their existing held-source and transaction/postimage proof.
Unclassified seed-producing metadata families and unsupported Enumeration
assets or identities SHALL refuse rather than silently insert or omit rows.

#### Scenario: Initial stage contains an empty and populated enumeration

- **GIVEN** an ordinary represented first preparation containing Enumeration owners with zero and several distinct declared values
- **WHEN** own apply creates the first configuration on either admitted profile
- **THEN** both exact relations, indexes, service data and their complete initial records SHALL be published atomically
- **AND** reference bytes SHALL represent the declared value UUIDs and ordinals SHALL preserve descriptor order
- **AND** all unrelated existing data SHALL remain unchanged and repeat apply SHALL be a no-op.

#### Scenario: Generated rows or layout cannot be proved

- **GIVEN** a duplicate, nil or malformed declared identity, unsupported seed-bearing shape, inconsistent target definition, missing or substituted generated record, or an invalid held source
- **WHEN** first publication or its completion proof is attempted
- **THEN** it SHALL refuse without publishing a changed infobase or reporting successful completion.

Live SQL acceptance, other seed families, subsequent structural transitions
and remaining interruption states are independent work. Bounded populated
ordinary File Enumeration repair is specified separately by the portable
config repair capability. Synthetic SQL tests are not a claim of live
acceptance.
