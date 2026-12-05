## ADDED Requirements

### Requirement: Publish measured scalar Configuration information changes

The ordinary main Configuration source compiler and exclusive publication
planner SHALL support changes to the measured Version, Vendor and
UpdateCatalogAddress string properties in the same native property tuple
as its localized information. Source compilation SHALL preserve the exact
string value and unrelated physical fields. Existing publication SHALL
admit only changes with valid native string preimages and postimages at the
schema-owned coordinates, an unchanged structural envelope (including the
existing unsigned-footer rule), and an otherwise conclusive nonstructural
verdict. It SHALL retain the staged data, unrelated configuration and
application rows, and the ordinary measured service epoch behavior.

#### Scenario: An existing configuration changes its information

- **GIVEN** an already published main Configuration with the measured root tuple
- **WHEN** its version, vendor or update-catalog address is edited and imported
- **THEN** source readback SHALL contain the exact new string values
- **AND** exclusive apply without the platform SHALL promote the staged root
- **AND** all unrelated properties and application data SHALL remain unchanged

#### Scenario: An unrelated field or malformed string is changed

- **GIVEN** a purported scalar information edit with an unknown tuple or a non-string value in a changed scalar coordinate
- **WHEN** the publication planner checks the complete physical descriptor preimage and postimage
- **THEN** it SHALL refuse the information-only admission before writing mutations

