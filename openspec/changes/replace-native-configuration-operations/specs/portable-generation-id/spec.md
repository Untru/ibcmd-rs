## ADDED Requirements

### Requirement: Native-free main configuration generation identity

`infobase config generation-id` SHALL read the effective main configuration
on File, PostgreSQL and MSSQL using their own readers and the shared
generation selection. The result SHALL be the native UUID little-endian
field representation as 32 lowercase hexadecimal digits followed by eight
zero digits, not a hash of an XML export. A genuinely empty effective
configuration SHALL return the nil identity. The read operation SHALL not
publish data, create CF/XML output, or invoke an external executable.
Unsupported extension/remote/managed connection selectors SHALL be refused.

#### Scenario: Effective staged and active generation

- **GIVEN** an applied configuration and a complete selected stage
- **WHEN** generation-id reads the main configuration before and after apply
- **THEN** it reports the selected staged identity before apply and the same
  identity after publication
- **AND** a genuinely incomplete unselected stage retains the ordinary
  export fallback to the active configuration.

#### Scenario: An empty created database

- **GIVEN** an empty effective configuration in an otherwise valid created base
- **WHEN** generation-id is requested
- **THEN** it returns forty zero digits without publication or an export.

### Requirement: Confirm a complete effective generation before stdout

The reader SHALL verify the effective header/part inventory, complete
native versions framing and every counted and uncounted native pair,
required service rows and the non-nil root descriptor identity/compatibility.
The historically measured uncounted tail SHALL NOT be treated as an
arbitrary pair-count limit. Unknown non-nil versions entries, missing
mandatory rows, inconsistent physical parts, malformed selected versions
and unfinished active operations SHALL refuse without a generation value.

#### Scenario: Corrupt or unconfirmed effective generation

- **GIVEN** selected effective rows with a declared nonexistent object,
  incomplete multipart inventory, or malformed required payload
- **WHEN** generation-id is requested
- **THEN** the operation refuses and emits no identity.

### Requirement: MSSQL generation queries stay on one owned read transaction

The MSSQL CLI SHALL retain one dedicated own read transaction with both
Config and ConfigSave locked before resolving effective rows. It SHALL
confirm both are ordinary local tables of the selected database, with visible
storage definitions, no security predicates on either table, no external or
remote archive relation, and unchanged table identity after lock acquisition.
Each base table lock SHALL have a COUNT_BIG receipt and its raw physical row
census SHALL agree with that count. Every part SHALL have non-null actual
binary length; the complete sum and contiguous part inventory SHALL agree
with its declared DataSize before the shared effective selection consumes
those same header vectors. A known dynamic-generation history row in that
census SHALL be read and confirmed before choosing the effective overlay.
It SHALL refuse a filtered or
unconfirmed inventory rather than infer an empty generation. It SHALL
return the identity only after completing the read and confirming rollback
and idle state. File and PostgreSQL SHALL use their own shared effective
reader; no platform process or permission change SHALL be used.

#### Scenario: Transaction or lock receipt is not confirmed

- **GIVEN** a missing lock receipt, interrupted transaction or unconfirmed
  rollback during MSSQL generation reading
- **WHEN** the operation would report its result
- **THEN** it refuses without emitting the generation.

#### Scenario: Ordinary unfiltered storage cannot be confirmed

- **GIVEN** absent catalog visibility, a non-ordinary relation, an unexpected
  table identity change, or a security predicate on either configuration table
- **WHEN** generation-id would resolve the effective inventory
- **THEN** it refuses, does not change permissions or security settings, and
  does not report a nil or current generation.

#### Scenario: Physical length or count is not certified

- **GIVEN** a listed non-service row with an absent final part or a raw header
  census that disagrees with the protected table's count
- **WHEN** generation-id reads either Config or ConfigSave
- **THEN** it refuses before selecting or emitting an effective identity
- **AND** a physically valid incomplete stage may retain the existing fallback.
