# Design: Canonical IR and Declarative Versioned Format Schemas (Phase 0)

## Architectural Separation

Phase 0 separates three concerns that were previously conflated across multiple crates:

1. **Canonical Semantic IR (`ibcmd-ir::ir`)**:
   - Represents domain semantics (`IrObject`, `IrValue`, `FormIr`) independently of
     wire revision tags, positional tuple indices, XML version headers, and EDT
     implicit-default omission rules.
   - Enforces fail-closed loss prevention via `check_profile_representability`
     (refusing both profile-absent fields and profile-absent enum values) and
     `validate_profile_compatibility` (enforcing profile `CompatibilityRule`s).
2. **Declarative Versioned Schemas (`ibcmd-format-schema`)**:
   - Models `ProfileId::V8_3_27` (`XML 2.20`) as the baseline and expresses
     `ProfileId::V8_5_1` (`XML 2.21`) and `ProfileId::V8_5_4` (`XML 2.22`) purely
     as inherited `ProfileDelta` records (`revision_override`, `added_fields` with
     `OrderAnchor`, `override_fields`, and `compatibility_rules`).
   - Accounts for every positional brace slot `0..arity` via `SlotAccounting`
     (`RevisionTag`, `Header`, `Field`, `FieldPairSecond`, `ConstDefault`,
     `IgnoredWithoutOutput`, `DeferredUnmodeled`), verified by
     `ResolvedSchema::validate_completeness()`.
3. **Single-Pass Codecs, Migrations, and Projections (`ibcmd-ir`)**:
   - `brace_codec`: encodes/decodes brace tuples, `Subsystem` rows, rev-59 `Form`
     trailers (all 8 optional panel masks), and rev-73/rev-48 form item tails
     directly in the target profile without `2.21 -> 2.20` conversion.
   - `xml_codec`: emits exact native Designer XML (UTF-8 BOM, CRLF, tabs, profile
     `version`, `xmlns:pal` for `>= V8_5_1`, canonical property order).
   - `edt_codec`: emits/parses EDT `.mdo` files and restores declared EDT implicit
     defaults (`Automatic`, `AutoFree`, `DontUse`, etc.) from `EdtBinding`.
   - `migrate`: isolates cross-profile semantic transformations (`IR -> IR`), such as
     projecting `FormInputField.AutoMarkIncomplete` to `MarkRequiredComplete` while
     keeping `FormTable.MarkRequiredComplete` unset (`#905`).
   - `si_project`: derives `.si` service-cache projections directly from `FieldSpec.si`
     annotations without duplicating per-field knowledge.

## Strangler Fig Rollout

Phase 0 introduces the two new crates alongside existing code with zero behavioral
changes to existing CLI commands. Subsequent phases (Phases 1–5 of `#953`) will
migrate production export, compilation, EDT, form, and restructuring paths onto
these crates incrementally via trunk-based PRs in `master`.
