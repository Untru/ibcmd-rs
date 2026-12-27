# Command field storage

## Boundary

The caller selects a field from ResolvedSchema by ObjectKind, ProfileId and
target revision. CommonCommand inherits BasicCommand.Picture and BasicCommand.Group.
CommandGroup.Picture uses the same picture layout. The field record itself carries
its revision. A value does not need a profile, owner or table of names to parse.
The owner retains its UUID, own name and property states in its header/context.

Use StoredPicture and StoredCommandGroup in ibcmd_ir::command_storage for the
physical fields. Decode checks shape, flags, static code membership and UUID
syntax. Encode writes the same wrapper. Keep the revision and coordinates even
if the semantic writer would choose defaults. A literal in the string member
must stay literal even if its text looks like a known name.

## Link and projection interfaces

After indexing, a validator takes a borrowed value plus the owning UUID, field,
profile and extension context. It checks each non-nil, non-builtin UUID against
the target kind (CommonPicture or CommandGroup) and scope. It reports missing
and wrong-kind targets against the owner and field. An unresolved but syntactically
valid UUID remains available to storage. Validation never rewrites a value.

A projection takes a borrowed value, profile, owner and a read-only index. It
derives a builtin name from the schema vocabulary, or looks up a target name
by UUID. Use the existing explicit 0:uuid fallback only where the output format
permits it. The resulting PictureIr or IrValue::Ref feeds the XML, EDT or .si
writer. Reverse name lookup belongs to import before physical encoding.

The field API is `decode(&Brace, label) -> Result<Self>` followed by
`encode(&self) -> Brace`. Projection and validation consume
`StoredCommandGroup::uuid()` or `StoredPicture::source()` and the picture
flags and coordinates. UUID equality for lookup ignores case. Encoding keeps
the original spelling. Decimal atoms must have canonical spelling so writing
cannot silently change the record.

## Compatibility and risks

ibcmd-ir row, migration, XML, EDT and .si codecs, ibcmd-metadata-blob,
ibcmd-metadata-model, ibcmd-dump and ibcmd-restructure-engine bootstrap code
consume IrObject. Keep these APIs until the command row migration. Replacing
IrValue::Ref globally would also change unrelated DB attributes and defaults.
Using the canonical picture writer here would upgrade revision 3 and erase
wire distinctions. Separate storage tests guard against drift.

## ValueKind inventory

Scope is ObjectKind::ALL × ProfileId::ALL, union by (kind, FieldId). The
audit at fb2382605 found all 36 variants, including 24 Picture and 21
CommandGroup pairs (count ObjectKind directly since XML tags can coincide).
The table is a migration contract. Only Picture and CommandGroup gain physical
codecs here. Preserve omitted, explicit and inherited states separately.

| ValueKind | Current IR | Physical identity | Projection and link checks |
| --- | --- | --- | --- |
| Bool, Int, UInt, Str, WrappedStr, Localized, KeyValueStringList | Scalars and lists | Value, wrapper and ordering | Profile spelling, no lookup |
| Uuid, EventName, Shortcut, XdtoQName | UUID, text or QName | Token, key or namespace/local pair | Format according to binding |
| Enum, EnumList, VersionToken | Tokens | Codes and default state | Profile tables |
| DesignTimeRef, WrappedDesignTimeRef, DesignTimeRefList, CompactDesignTimeRefList | Ref or RefList | UUIDs and wrapper | Resolve names, check expected_kind when present |
| Picture | PictureIr | Presence, zero, code, UUID or literal | Vocabulary or CommonPicture |
| CommandGroup | Ref | Wrapped UUID including nil and standard groups | Vocabulary or CommandGroup |
| Color, EnumValueColor, StyleValue | Color, text or style | Direct data, palette code or style target | Only linked variants need palette or StyleItem context |
| Handler, XdtoPackageList | Text and packages | Module UUID + method or package UUID/URI | Module path or package index |
| FunctionalOptionContent, CommonAttributeContent | References or content items | Typed paths or object UUID + use and condition UUID | Resolve under owner, validate target kinds |
| FieldRefList, StandardAttributes, StandardTabularSections, Characteristics | Paths and nested IR | Owner-relative codes, UUIDs, type IDs | Owner and base context for inherited paths |
| LinkByType, ChoiceParameterLinks, ChoiceParameters | Nested IR | Type and field segments, typed payload | Resolve by owner and parameter type |
| TypeDescription, TypedValue | TypePattern and typed values | Pattern, type ID, literal or UUID | Validate type, project references only for linked alternatives |

The wrapped string constant, compact empty list and XDTO designer depth
belong to the field binding. Resolve a condition UUID only when the content
variant carries one. The profile controls whether an automatic enum color is
implicit or an explicit palette reference is representable.

Profile deltas and extension inheritance affect interpretation. Rules depending
on type exclusions, nil vs empty fill values, inherited lengths, base enums,
predefined IDs or external constant patterns belong to a derived validated
view. Preserve the underlying values for writing.
