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
| `predefined_item_name` | Projection, stored value UUID | Return a short name only if all indexed entries for the UUID agree. For an owner-qualified reference, the export resolver uses `predefined_item_in`. |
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
projection rejects an unknown type or missing value. With raw references
enabled, a missing type or an otherwise unresolved value can produce
`type_uuid.value_uuid`. This spelling does not establish the type or prove
membership. Once the owner is known, a conflicting local object or a known
base UUID that cannot resolve under that owner still causes an error.

## Export boundary

An ordinary `opaque` entry can leave a partial tree. Even with
`--fail-on-opaque`, the [storage check](COMMANDS.md) runs after writing.
For a selected descriptor with a known `BaseEnumConflict`, the
[publication check](../crates/ibcmd-dump/src/mssql_dump/model_export.rs)
rejects the export before `--overwrite` clears the previous tree. This
guarantee covers that conflict only. The deferred field path is tracked in #1485.

## Coverage map

| Suite | Scope |
| --- | --- |
| [adopted_register_enum](../crates/ibcmd-ir/tests/adopted_register_enum.rs) | EDT to XML and back for sparse register fields, enum bindings and property controls. |
| [db_adoption_review](../crates/ibcmd-ir/tests/db_adoption_review.rs) | EDT adoption flags, child namespaces and checked empty versus omitted attributes. |
| [extension_adopted](../tests/extension_adopted.rs) | Expected files for adopted objects and extended modules and forms on 8.3.27.2214. |
| [extension_export](../tests/extension_export.rs) | Root XML, module text, degraded root properties and refusal of inconsistent `configinfo`. |
| [extension_v85](../tests/extension_v85.rs) | Complete native tree comparison on 8.5.1.1529, with `ConfigDumpInfo.xml` checked separately. |

Three tests isolate changes of base context.

- [`design_time_enum_rechecks_value_availability_across_bases`](../crates/ibcmd-metadata-model/src/metadata_model/export.rs)
  projects one stored pair with and without the value, then with it again.
  It checks the original UUIDs and wire bytes even on refusal.
- [`adopted_constant_choice_parameter_checks_base_owner_after_decode`](../crates/ibcmd-metadata-model/src/metadata_model/simple.rs)
  checks an unknown type, a catalog owner and the correct enum owner against
  one decoded Constant per profile, preserving the object and encoded row.
- [`foreign_base_enum_preserves_previous_extension_export`](../tests/coverage_round_trip.rs)
  uses the same 8.3.27.2214 CFE with two `--base-source` trees. In A the
  UUID identifies a value of `Enum.CovExternalEnum`. In B it identifies the
  enum itself. With and without `--fail-on-opaque`, the test expects exit 2
  and `export_failed` naming the value UUID and owner. It compares the inputs,
  CFE and previous export including `keep.txt` and `.user/notes.txt`.
