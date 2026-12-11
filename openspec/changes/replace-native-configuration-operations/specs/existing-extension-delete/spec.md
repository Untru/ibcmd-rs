## ADDED Requirements

### Requirement: Bounded own deletion of an existing ordinary local extension

The `infobase config extension delete --name=<name>` route SHALL remove an
existing ordinary local extension with no own physical tables across File,
PostgreSQL, and SQL Server without invoking any native platform executable.

#### Scenario: Deleting an active or staged ordinary local extension

- **GIVEN** a settled ordinary configuration on File, PostgreSQL, or SQL Server with one or more local extensions whose storage does not own physical tables or scheduled-job namespaces in `Params`
- **WHEN** `infobase config extension delete --name=<name>` is invoked for an existing extension
- **THEN** a single held locked mutation SHALL delete only the selected `_ExtensionsInfo` row and any `<prefix>__*` rows owned by that extension in `ConfigCASSave`
- **AND** every remaining peer extension row in `_ExtensionsInfo`, all `ConfigCAS` rows, main configuration, `DBSchema`, `Params`, and `Files` SHALL remain byte-identical
- **AND** deleting a missing extension SHALL refuse with exit code 1 and the native diagnostic without modifying the database.

#### Scenario: Refusing extensions with own physical storage or unsettled state

- **GIVEN** an extension that owns a `DBNames-Ext-<prefix>` namespace, `<prefix>__*` Params entries, or a scheduled-job service group, OR an unsettled main/restructuring state
- **WHEN** `infobase config extension delete --name=<name>` is invoked
- **THEN** the command SHALL fail closed before modifying any table or backup.
