# Base configuration lookups for extensions (#1484)

The source adapter `ContextResolver` supplies `BaseValidation`. The export
adapter `ExportResolver` supplies `BaseProjection`. The two optional accessors
on [RefResolver](../crates/ibcmd-ir/src/ir.rs) default to no base. A resolver
that used to override one of these methods now implements the corresponding
trait and returns it from the accessor. Ordinary object and type lookups
remain on `RefResolver`.

| Method | Context and input | Decision |
| --- | --- | --- |
| `predefined_item_id` | Validation, owner kind, name and item | Resolve a named source item under its owner. Propagate lookup errors. An unavailable item cannot be encoded by guessing a UUID. |
| `external_constant_pattern` | Validation, extended object UUID | At attribute body encoding, only an adopted Constant without a Type can inherit the pattern. Missing evidence fails the write. An explicit Type wins. |
| `base_design_time_owner` | Projection, generated type ID | Consult the base only when the local generated type does not identify a reference family. A nil value with a known owner renders as EmptyRef. |
| `predefined_item_in` | Projection, owner and stored value UUID | After checking the local enum value, use the item name only under its indexed owner. |
| `resolve_base_enum_value` | Projection, type ID, owner and value UUID | Require the indexed owner to agree. A known base identifier under another owner or kind fails. Only an export that allows unresolved database references can emit an unknown UUID pair. |
| `type_excludes_string` | Projection, declared type pattern | Only a two-member empty string FillValue with proven exclusion of string projects to undefined. An unknown type preserves the string. An existing undefined value requires no type lookup. |
| `inherits_tabular_line_length` | Projection, tabular section UUID | Use indexed adoption for normalized CFE headers. Direct adopted headers use their own property controls, including V4. Only an inherited stored zero can round-trip through the inherited-zero marker. |

## Limits of the evidence

The [attribute body codec](../crates/ibcmd-ir/src/db_object_codec.rs) reads
the base pattern at write time. One decoded XML object can therefore be
written under two base contexts without adding a Type or changing control
flags in the source object. Incremental Constant patches keep the existing
stored type on omission. Other attribute owners retain their own type rules.

[Design-time references](../crates/ibcmd-ir/src/typed_value.rs) remain
`StoredDesignTimeRef` in the physical IR. Projection normalizes identifiers
for lookup and leaves the original pair intact for serialization. A strict
export rejects unknown types, missing values and conflicts with a local
object. An export configured to preserve unresolved database references
still rejects a value known to belong to another owner. The deferred field
path is tracked in #1485.
