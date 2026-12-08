# Tasks: Phase 0 — Canonical IR and Declarative Versioned Format Schemas

- [x] Add `crates/ibcmd-format-schema` workspace crate with `ProfileId` lineage (`V8_3_27`, `V8_5_1`, `V8_5_4`), `ResolvedSchema`, `ProfileDelta`, `SlotAccounting`, and `validate_completeness()`.
- [x] Author declarative proof schemas for `Subsystem`, `Configuration` (rev `68`, rev `76` with paired `(38, 62)` `InterfaceCompatibilityMode`, and `V8_5_4` `Version8_1` refusal), `Catalog`, `Form` (rev `50`/`59`), `FormTable` (rev `55`/`73`), and `FormInputField` (rev `48`).
- [x] Add `crates/ibcmd-ir` workspace crate with `IrObject`/`IrValue`/`FormIr`, fail-closed representability and compatibility validators, single-pass `brace_codec`, `xml_codec`, `edt_codec`, isolated `migrate`, and schema-driven `si_project`.
- [x] Prove byte-for-byte native `Diff=0` parity and architectural invariants in `crates/ibcmd-ir/tests/phase0_parity.rs` against real `8.3.27.2214` and `8.5.1.1529` fixtures.
- [x] Validate OpenSpec (`--strict`), `cargo fmt`, `cargo clippy -D warnings`, `cargo test --locked`, `validate-physical-adapter-policy.ps1`, and `edt_release_audit_test.py`.
