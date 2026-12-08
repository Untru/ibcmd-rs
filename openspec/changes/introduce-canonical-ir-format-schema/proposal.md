# Introduce Canonical IR and Declarative Versioned Format Schemas (Phase 0)

## Why

Refs #953. Metadata, managed-form, and EDT conversion across `ibcmd-rs` currently
spans multiple duplicated pipelines (`ibcmd-dump`, `ibcmd-metadata-model`,
`ibcmd-metadata-blob`, `ibcmd-compiler`, `ibcmd-edt`, `ibcmd-restructure-engine`)
and relies on `2.21 -> 2.20` down-conversion / XML string patching for 8.5.1
forms. Adding new platform profiles (`8.5.4` / XML `2.22` and later) currently
requires editing four or more separate codecs per property.

Phase 0 establishes the architectural foundation — two isolated, zero-legacy-impact
crates (`ibcmd-format-schema` and `ibcmd-ir`) — and proves them on four
representative object families (`Subsystem`, `Configuration`, `Catalog`, and
`Form` + `FormTable` + `FormInputField`) against real native `8.3.27.2214` (`2.20`)
and `8.5.1.1529` (`2.21`) fixtures plus a `V8_5_4` (`2.22`) scalability delta
before Phase 1+ Strangler Fig consolidation begins.

## What changes

- Add workspace crate `crates/ibcmd-format-schema`:
  - Declarative `ProfileId` lineage (`V8_3_27` -> `V8_5_1` -> `V8_5_4`), `FieldSpec`,
    `ValueMap`, `BraceSlot` (including `TuplePair` for rev-76 `InterfaceCompatibilityMode`
    at slots `38`/`62`, `FormRootTrailer`, and `FormItemTail`), `XmlBinding`,
    `EdtBinding`, `SiProjection`, complete `SlotAccounting`, `ProfileDelta`
    (with anchored XML/EDT insertion, field overrides, and `CompatibilityRule`),
    and `ResolvedSchema::validate_completeness()`.
  - Author complete proof schemas for `Subsystem`, `Configuration`, `Catalog`,
    `Form`, `FormTable`, and `FormInputField`.
- Add workspace crate `crates/ibcmd-ir`:
  - Version-agnostic semantic IR (`IrObject`, `IrValue`, `FormIr`) with fail-closed
    profile representability (`check_profile_representability`) and compatibility
    validation (`validate_profile_compatibility`).
  - Direct single-pass schema-driven codecs (`brace_codec`, `xml_codec`, `edt_codec`),
    isolated `migrate` pass (`IR -> IR`), and schema-driven `.si` projection (`si_project`)
    with zero `2.21 -> 2.20` down-conversion or XML string patching.
- Add native parity suite `crates/ibcmd-ir/tests/phase0_parity.rs` proving:
  - Byte-for-byte `Diff=0` across all 19+ native `8.3.27.2214` and `8.5.1.1529`
    `Subsystem` XML/CF-Brace/EDT fixtures and `.si` projections.
  - Real native `Configuration` `rev 68` (`8.3.27.2214`) and `rev 76` (`8.5.1.1529`)
    CF tuple decoding, paired `(38, 62)` interface compatibility codes, EDT implicit
    default restoration, and `V8_5_4` (`XML 2.22`) compatibility refusal (`Version8_1`).
  - Real native `Catalog` XML <-> IR <-> EDT round-trip across `8.3.27` and `8.5.1`.
  - Direct single-pass `Form` rev `59` (all 8 optional panel masks `0..8`), `FormTable`
    rev `73`, `FormInputField` rev `48`, and isolated `migrate_form` (`V8_3_27 -> V8_5_1`).
- Keep all existing production CLI pipelines untouched in Phase 0; no guarded
  physical adapter baselines or release-audit pins are weakened.
