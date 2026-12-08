## ADDED Requirements

### Requirement: Add one ordinary reference attribute to an existing File Catalog

The exclusive File publisher SHALL support adding one unindexed, nonnullable
attribute on an existing ordinary Catalog that references an already
declared ordinary Catalog. The built definition, DBNames allocation,
physical column, and XDTO reference property SHALL agree on the held
target and the selected exact platform build.

#### Scenario: A populated Catalog receives one direct reference

- **GIVEN** an ordinary File Catalog with existing rows and a complete held
  descriptor, service cache, DBNames and physical table inventory
- **WHEN** one ordinary attribute declares a reference to the same Catalog
  or another retained Catalog, on 8.3.27.2214 or 8.5.1.1529
- **THEN** its new column stores the zero reference value and existing
  non-version cells, retained references and unrelated tables are preserved
- **AND** the existing File backup contains the exact staged generation,
  and repeating a completed application preserves the database bytes

#### Scenario: The reference preimage is inconsistent

- **GIVEN** a selected stage without a unique retained Catalog reference
  binding across NamesTables, both descriptor generations, DBNames and
  DBSchema
- **WHEN** the stage is planned
- **THEN** the publisher SHALL refuse it without changing the active file
  or the last valid backup
