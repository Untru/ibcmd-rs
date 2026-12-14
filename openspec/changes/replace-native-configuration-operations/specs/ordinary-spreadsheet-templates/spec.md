## ADDED Requirements

### Requirement: Publish owner-bound ordinary spreadsheet templates
The ordinary first publisher SHALL preserve exactly framed SpreadsheetDocument
CommonTemplate bodies bound to a declared owner and physical body suffix.
The reader SHALL share the compiler's strict MOXCEL layout validation,
check the literal export prefix and require the document's counted sections. The
publisher SHALL reject a wrong descriptor, unknown suffix, damaged stream,
foreign header, unsupported revision or noncanonical trailer before writing.

#### Scenario: Load a spreadsheet from XML and CF
- **GIVEN** the public spreadsheet fixture on either supported dialect
- **WHEN** first application promotes XML or CF to active configuration
- **THEN** the ordinary registry includes the template identity and name
- **AND** the stored body remains byte-identical to the staged body
- **AND** XML exports of staged and active configuration match

#### Scenario: Unchanged spreadsheet on full reimport
- **WHEN** both complete stored parts agree and the owner and body retain
  their version entries
- **THEN** validate the complete body with the same strict codec
- **AND** leave changed spreadsheet bodies outside the scalar edit route

#### Scenario: Malformed spreadsheet
- **WHEN** the owner or suffix does not match or the stored body fails validation
- **THEN** publication refuses without changing either configuration

#### Scenario: Retain an earlier spreadsheet body from CF
- **GIVEN** a stored revision-6 spreadsheet in a saved CF fixture
- **WHEN** first publication verifies its complete record
- **THEN** require its own header, matching root revision, short language record and print layout
- **AND** preserve the original bytes without adding the revision-12 trailer
- **AND** standalone strict compilation continues to require revision 12

#### Scenario: Retain a revision-1 spreadsheet from a legacy CF
- **WHEN** ordinary publication encounters the measured revision-1 binary header
- **THEN** it SHALL require the matching root revision, shortened language
  record, complete counted document sections and the two final zero fields
- **AND** it SHALL require quoted current and default languages, the literal
  flag 1 and a counted sequence of three strings per language
- **AND** it SHALL require the measured empty print area with its nil columns
  UUID, repeat row bounds, zero repeat columns, two reserved zeros and colour indices
- **AND** a nonempty area SHALL fail before publication because the exporter
  cannot recover repeat rows and group colours from that layout
- **AND** it SHALL refuse a partial or extended tail and preserve the
  standalone revision-12 contract
