## ADDED Requirements

### Requirement: Declarative versioned format schemas resolve through explicit profile deltas

The schema crate `ibcmd-format-schema` SHALL define `ProfileId` lineage
(`V8_3_27` -> `V8_5_1` -> `V8_5_4`) and resolve every `(ObjectKind, ProfileId)`
pair by applying ordered `ProfileDelta` layers onto a baseline schema. Every
resolved schema SHALL pass `validate_completeness()`, verifying exact tuple
arity, complete per-slot `SlotAccounting`, and uniqueness of field identifiers,
XML tags, and EDT tags.

#### Scenario: Every proof object and profile satisfies completeness

- **GIVEN** the proof objects `Subsystem`, `Configuration`, `Catalog`, `Form`, `FormTable`, and `FormInputField`
- **WHEN** `ResolvedSchema::resolve` is called for `V8_3_27`, `V8_5_1`, and `V8_5_4`
- **THEN** `validate_completeness()` succeeds for every `(ObjectKind, ProfileId)` pair

#### Scenario: Future profile delta inherits parent fields and enforces compatibility rules

- **GIVEN** the `V8_5_4` (`XML 2.22`) delta layered over `V8_5_1`
- **WHEN** a `Configuration` with `CompatibilityMode=Version8_3_27` and `V8_5_1` `Caption` is encoded for `V8_5_4`
- **THEN** encoding succeeds with `version="2.22"` and preserves `<Caption>`
- **AND** encoding a `Configuration` with `CompatibilityMode=Version8_1` for `V8_5_4` fails closed

### Requirement: Canonical IR codecs operate single-pass with fail-closed profile boundaries

The IR crate `ibcmd-ir` SHALL provide direct single-pass `Brace`, `Designer XML`,
and `EDT .mdo` codecs driven solely by `ResolvedSchema`, without `2.21 -> 2.20`
down-conversion or XML string patching. Codecs SHALL fail closed whenever an
`IrObject` holds a non-default field or enum value that cannot be represented in
the target `ProfileId`.

#### Scenario: Native 8.3.27 and 8.5.1 Subsystems round-trip byte-for-byte across all formats

- **GIVEN** real native `8.3.27.2214` (`2.20`) and `8.5.1.1529` (`2.21`) `Subsystem` Designer XML fixtures and CF brace rows
- **WHEN** decoded into `IrObject` and encoded across Designer XML, CF brace, and EDT `.mdo`
- **THEN** Designer XML output matches native bytes with `Diff=0` and re-encoded CF brace AST matches the native row identically

#### Scenario: Target profile refuses unrepresentable fields and enum values

- **GIVEN** an `IrObject` containing a `V8_5_1`-only field (`Configuration.Caption`, `Form.ChildItemsTitleLocation`) or `V8_5_1`-only enum value (`Configuration.InterfaceCompatibilityMode=TaxiEnableVersion8_5`)
- **WHEN** encoded targeting `ProfileId::V8_3_27`
- **THEN** encoding fails closed with a representability error before emitting bytes

### Requirement: Managed form 8.5 extensions and migrations are schema-driven and isolated

`Form` (`rev 59`), `FormTable` (`rev 73`), and `FormInputField` (`rev 48`) codecs
SHALL read and write profile-specific trailers and item tails directly via
`ResolvedSchema`. Cross-profile semantic transformations SHALL execute exclusively
in the isolated `migrate` pass (`IR -> IR`).

#### Scenario: Rev-59 Form root trailer encodes and decodes across all 8 optional panel masks

- **GIVEN** a rev-59 `Form` root trailer with any optional panel bitmask `0..8` over logical panel slots `[2, 3, 9]`
- **WHEN** `ChildItemsTitleLocation` is encoded and decoded directly via `encode_form_root_trailer` and `decode_form_root_trailer`
- **THEN** logical slot `8` round-trips losslessly across all 8 masks and all valid enum states

#### Scenario: Isolated V8_3_27 to V8_5_1 form migration distinguishes InputField and Table

- **GIVEN** a `V8_3_27` `FormIr` containing a `FormTable` and a `FormInputField`, both with `AutoMarkIncomplete=true`
- **WHEN** `migrate_form` migrates the form from `V8_3_27` to `V8_5_1`
- **THEN** `FormInputField.MarkRequiredComplete` is projected to `true` while `FormTable.MarkRequiredComplete` remains unset

### Requirement: Service-cache projections derive directly from schema metadata

`ibcmd-ir::si_project` SHALL derive `Subsystem` `.si` projection inputs
(`registry_flags`, `help_picture`, reversed `content_uuids`, `use_one_command`,
and `explanation`) purely from `FieldSpec.si` annotations on `ResolvedSchema`.

#### Scenario: Subsystem .si projection preserves flags, picture metadata, and reversed content order

- **GIVEN** a `Subsystem` `IrObject` with explicit `IncludeHelpInContents`, `IncludeInCommandInterface`, `UseOneCommand`, `Explanation`, and ordered `Content` references
- **WHEN** `project_subsystem_si` runs against `ResolvedSchema`
- **THEN** it emits the exact registry flag pair, help picture descriptor, reversed content UUID sequence, command flag, and localized explanation
