# Metadata header (`MdObject`): wire specification and revisions

Status: **confirmed by platform samples and tests** for revisions V0–V4.
Scope: the `MdObject` metadata header in CF/1CD/SQL metadata descriptor rows.
This document is a format specification, not a description of the current
production migration state.

## 1. What the metadata header is

Every metadata descriptor row contains one or more **metadata headers**
(`md-header`) describing an `MdObject`: its UUID, name, synonym, comment and
extension adoption state. A header is not:

- the CF container/archive header (page size, version, TOC);
- the record revision tag around a descriptor row (`{3,0,...}` for a
  StyleItem, `{3,...}` for a Style record, `{6,...}` for a Role record, etc.);
- a form header or a template header.

A descriptor row wraps the header into an object-specific record. For example:

```text
Style:     {1, {3, <md-header>}, 0}
StyleItem: {1, {3, 0, <value>, <md-header>}, 0}
Role:      {1, {6, <md-header>, ...}, 0}
```

The numbers `1`, `3`, `6` in these examples belong to the **record layouts**,
not to the header revision. The header has its own tag at member 0.

Configuration roots wrap the header one level deeper:

```text
{0, {<md-header>}}
```

A raw header of revision `V0` starts with `{0,{...}}` too, but is a list of at
least five members (`{0,{0,0,<uuid>},"Name",...}`). A configuration wrapper has
exactly two members: `0` and one inner header list. The distinction is by length
and nesting, never by the first atom alone.

## 2. Canonical semantic model

The canonical model is revision-independent. It follows the EDT xcore class
`MdObject`:

```rust
struct MdObjectHeader {
    uuid: Uuid,
    name: String,
    synonym: Vec<(language: String, text: String)>,
    comment: String,
    belonging: ObjectBelonging,              // Native | Adopted
    extended_configuration_object: Option<Uuid>, // None == NIL UUID
    property_states: Vec<(Uuid, PropertyState)>,
    added_values: Vec<(Uuid, PropertyState, Brace)>,
    manual_check_properties: Vec<Uuid>,      // V4 CheckedManual GUIDs
    action_on_configuration_object_missing: ActionOnConfigurationObjectMissing,
}
```

EDT `MdObject` fields and their brace binding:

| Field | XML / EDT | Wire representation |
|---|---|---|
| `uuid` | root `uuid` attribute | `{0,0,<uuid>}` in V0, `{1,0,<uuid>}` in V1–V4. V1 accepts both. |
| `name` | `<Name>` / `<name>` | header member 2, quoted string |
| `synonym` | `<Synonym>` / `<synonym>` | member 3, localized string |
| `comment` | `<Comment>` / `<comment>` | member 4, quoted string |
| `objectBelonging` | `<ObjectBelonging>` / `<objectBelonging>` | Tail member `belonging` (`0` for native, `1` for adopted) in V1–V4. |
| `extendedConfigurationObject` | `<ExtendedConfigurationObject>` / `<extendedConfigurationObject>` | V2–V4 tail `extendedUuid` (`NIL` means identity mapping) |
| `manual_check_properties` | `<xr:PropertyState>` with `<xr:State>CheckedManual</xr:State>` | V4 tail `K, (propertyGUID) * K` |
| `actionOnConfigurationObjectMissing` | `<ActionOnConfigurationObjectMissing>` | V4 trailing enum code: `Error=0`, `Warning=1`, `Ignore=2`, `Auto=3` |

`ActionOnConfigurationExtensionChangeError` is not part of the header: it is
the trailing enum field of `CommonTemplate` revision 5 and `BasicForm`
revision 15 (`Error=0`, `Warning=1`, `Ignore=2`), projected to XML 2.22 as
`<ActionOnConfigurationExtensionChangeError>`.

In the class archive `MdClass.xcore` (versions 2020.1 through 2026.1 were
compared):

- `MdObject` is the abstract base with these fields;
- `extendedConfigurationObject` appears starting from EDT 2020.3;
- `Style extends MdObject` has no own persisted fields; `style` and
  `suppressObject` are transient `@ExternalProperty` fields (the latter appears
  starting from EDT 2022.1) and never enter the header or CF/XML wiring.

`StyleItem` and other classes inherit the same header fields. Child objects
(attributes, tabular sections, form/template records) reuse the same header
wire layouts even where they are not direct `MdObject` subclasses in EDT.

## 3. Common lexical rules

- Braces: `{a,b,...}`; strings `"..."` escape `"` by doubling (`""`).
- Localized string: `{N,"lang1","text1",...}`; `{0}` is empty.
- UUID: 36 characters `xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx`; comparison and
  canonical output are lowercase. `NIL_UUID` is
  `00000000-0000-0000-0000-000000000000`.
- CRLF/LF and whitespace between braces are formatting, not semantics.
- Inside a localized string, text is normalized to `\n` on decode; platform
  output uses the stored CRLF convention where applicable.
- Numbers are decimal atoms (`0`, `1`, `2`, ...). Lists are brace lists.
- A header always starts with `{<revision_tag>,{<identity_tag>,0,<uuid>},...}`.

Identity policy by revision:

| Identity | Shape | Allowed in |
|---|---|---|
| legacy | `{0,0,<uuid>}` | V0, V1 |
| current | `{1,0,<uuid>}` | V1, V2, V3, V4 |

Writer canonicalizes the identity to `{1,0,<uuid>}`. Legacy identity is
accepted for reading only.

## 4. Revision table

`MD_HEADER_REVISIONS` defines V0 through V4. V4 is the variable-length 8.5.4
layout; every counted section may be non-empty. Unknown revisions or malformed
lengths fail closed.

| Revision | Tag | Identity policy | Tail after `comment` | Write |
|---|---:|---|---|---|
| V0 | `0` | legacy only | none | decode-only |
| V1 | `1` | legacy or current | `belonging, N, (guid, state) * N` | decode-only |
| V2 | `2` | current only | `belonging, N, (guid, state) * N, extendedUuid` | V2/V3 |
| V3 | `3` | current only | `belonging, N, (guid, state) * N, extendedUuid, M, (guid, state, value) * M` | V3 (older profiles) |
| V4 (8.5.4) | `4` | current only | `belonging, N, (guid, state) * N, extendedUuid, M, (guid, state, value) * M, K, (guid) * K, action` | V4 (`V8_5_4`) |

Writer support is deliberately narrower than reader support: legacy V0/V1 are
never emitted. `MdHeaderRevision::for_profile` selects V4 for `V8_5_4` and V3
for earlier profiles; `WriteTarget::V4` also selects V4 directly.

## 5. Revision V0

```text
{0,{0,0,<uuid>},"Name",<synonym>,"Comment"}
```

No tail at all: no `belonging`, no property states, no extended object, no
added values. Defaults in the canonical model:

```text
belonging = Native
extended_configuration_object = None
property_states = []
added_values = []
```

Example (form record header):

```text
{0,{0,0,<uuid>},"Форма1",
 {1,"ru","Форма"},""}
```

Example (configuration wrapper):

```text
{0,{0,{0,0,<uuid>},"Конфигурация",{0},""}}
```

Canonical V3 output:

```text
{3,{1,0,<uuid>},"Name",<synonym>,"Comment",0,0,<nil>,0}
```

V0 is found in old configuration containers (`version {216,0}` and earlier
compatibility modes). Its header occurs inside Configuration, Language, StyleItem,
forms, templates and other records; it is not form-specific.

## 6. Revision V1

```text
{1,{<identity>,0,<uuid>},"Name",<synonym>,"Comment",
 belonging, N, (property_guid, state) * N}
```

- Ordinary configuration samples carry `belonging = 0`; extension samples
  carry `belonging = 1` for an adopted object.
- `N` is the number of `(property_guid, state)` pairs.
- `N = 0` gives tail `0,0` (ordinary) or `1,0` (adopted).
- Nonzero pairs were observed in ordinary configurations for:
  - `Configuration`: `CommandInterface` state 3 and
    `MainSectionCommandInterface` state 3;
  - `Subsystem`: `CommandInterface` state 3;
  - `Template`: `Template` block state 3;
  - `Form`: `Form` block state 3;
  - `Role`: `Rights` block state 3;
  - `XDTOPackage`: `Namespace` state 2 and `Package` state 2.
- Both `{0,0,<uuid>}` and `{1,0,<uuid>}` identities occur in V1 samples.
- For ordinary (`belonging = 0`) objects the pairs are legacy property-state
  annotations. They are validated on read and dropped when mapped to the
  canonical model: XML carries no trace of them, and platform canonical output
  writes V3 defaults. For adopted (`belonging = 1`) objects they are kept as
  the extension's property states.
- V1 is decode-only.

Example with `N = 1` (state 3 = Extended):

```text
{1,{0,0,<uuid>},"Роль1",{0},"",
 0,1,3245b9fe-57f9-43dc-9c11-030f0617ce16,3}
```

Example with `N = 2` (Configuration command interfaces):

```text
{1,{0,0,<uuid>},"Конфигурация",{0},"",
 0,2,
 7f676314-716a-4d54-8335-a71a3857b21c,3,
 9dfcabbf-6a7a-48aa-8721-df5e78b367c6,3}
```

Canonical V3 output for either example is always:

```text
{3,{1,0,<uuid>},"Name",<synonym>,"Comment",0,0,<nil>,0}
```

## 7. Revision V2

```text
{2,{1,0,<uuid>},"Name",<synonym>,"Comment",
 belonging, N, (property_guid, state) * N, extendedUuid}
```

The tail has no added-values section. `extendedUuid` is either the base object
UUID or `NIL_UUID` (identity mapping).

### Native object

```text
{2,{1,0,<uuid>},"Name",<synonym>,"Comment",
 0,0,00000000-0000-0000-0000-000000000000}
```

### Native object with legacy property states

A V2 sample may still carry the same legacy pairs as V1, for example a
Configuration with two state-3 pairs. The canonical reader validates the pairs
and drops them for `belonging = 0`:

```text
{2,{1,0,<uuid>},"Конфигурация",{0},"",
 0,2,
 7f676314-716a-4d54-8335-a71a3857b21c,3,
 9dfcabbf-6a7a-48aa-8721-df5e78b367c6,3,
 00000000-0000-0000-0000-000000000000}
```

Canonical V3 result:

```text
{3,{1,0,<uuid>},"Конфигурация",{0},"",0,0,<nil>,0}
```

### Adopted object

```text
{2,{1,0,<uuid>},"Name",<synonym>,"Comment",
 1,2,<prop1>,2,<prop2>,3,<base-uuid>}
```

- `belonging = 1` marks an object adopted by an extension.
- `property_states` are meaningful for adopted objects and are preserved.
- `extendedUuid = NIL_UUID` means mapping by the same UUID; a non-nil UUID is
  the base configuration object when the mapping is not by identity.
- V2 has no added-values section. Writing a canonical model that has added
  values to target V2 simply drops that section (schema-driven downgrade).

## 8. Revision V3

```text
{3,{1,0,<uuid>},"Name",<synonym>,"Comment",
 belonging, N, (property_guid, state) * N, extendedUuid,
 M, (property_guid, state, value) * M}
```

This is the canonical modern layout.

### Native object

```text
{3,{1,0,<uuid>},"Name",<synonym>,"Comment",
 0,0,00000000-0000-0000-0000-000000000000,0}
```

Explicit defaults: `belonging = 0`, property count `0`, extended object NIL,
added-value count `0`. Platform samples written by 8.3.20+ contain all headers
in this exact shape, with no legacy pairs.

### Adopted object

```text
{3,{1,0,<uuid>},"Владелец",{0},"",
 1,2,<prop1>,2,<prop2>,3,<base-uuid>,0}
```

With one added/widened value:

```text
{3,{1,0,<uuid>},"Владелец",{0},"",
 1,2,<prop1>,2,<prop2>,3,<base-uuid>,
 1,<prop2>,3,{"Pattern"}}
```

Here the first `1` after `extendedUuid` is `M = 1`; the triple is
`(property_guid, state, value)`. The value is a full brace node and may be a
list (for example a type description).

## 9. Property state codes

| Code | Name | Meaning |
|---:|---|---|
| `0` | NotControlled | property is not controlled / inherited |
| `2` | Recorded / Controlled | property records/controls its value |
| `3` | Extended | property is overridden/extended |
| `4` | Notify | notification state, only for known notification properties |

Validation rules:

- property GUID must be a valid UUID;
- state must be one of `0`, `2`, `3`, `4`; any other value fails closed;
- state `4` is allowed only for the known notification property GUIDs
  `EVENT_SUBSCRIPTION_SOURCE` and `EXTENDED_OBJECT_PROPERTY`;
- a property GUID cannot simultaneously be `NotControlled` (`0`) and have a
  non-zero state;
- an added value cannot target a property marked `NotControlled`;
- exact list lengths are required; extra fields after the tail fail closed.

Legacy state GUIDs observed in V1/V2 ordinary headers and their property
meanings:

| GUID | Meaning | State observed |
|---|---|---|
| `7f676314-716a-4d54-8335-a71a3857b21c` | `CommandInterface` | 3 |
| `9dfcabbf-6a7a-48aa-8721-df5e78b367c6` | `MainSectionCommandInterface` | 3 |
| `8eb4fad1-1fa6-403e-970f-2c12dbb43e23` | `Template` block | 3 |
| `32e087ab-1491-49b6-aba7-43571b41ac2b` | `Form` block | 3 |
| `3245b9fe-57f9-43dc-9c11-030f0617ce16` | `Rights` block | 3 |
| `c8a6c337-57d5-479f-84c5-76c73e6761ee` | `Namespace` | 2 |
| `2153da00-9515-40fd-b57e-39adf28c839f` | `Package` block | 2 |

## 10. Reading and writing rules

### Reader

The reader uses the section order in the revision table.

1. unwrap a two-member configuration wrapper `{0,{...}}`;
2. read the revision tag and dispatch to the revision spec;
3. validate identity policy and decode `uuid`, `name`, `synonym`, `comment`;
4. iterate the revision's ordered tail sections:
   - `Const("0")` — verify literal;
   - `ObjectBelonging` — decode `0`/`1`;
   - `PropertyStates` — read `N` pairs; keep only when `Adopted`; for `Native`
     validate and drop legacy pairs;
   - `ExtendedObject` — decode UUID, NIL → `None`;
   - `AddedValues` — read `M` triples;
   - `ManualCheckProperties` — read `K` UUIDs;
   - `ActionOnConfigurationObjectMissing` — decode one of `0..=3`;
5. reject any unconsumed trailing fields;
6. validate canonical invariants (uuid shapes, state conflicts, notify GUIDs,
   native object has no extension tail fields).

Result: one canonical `MdObjectHeader`, independent of the input revision.

### Writer

The writer takes a target `MdHeaderRevision`:

- V0/V1 (`writable = false`) → error;
- V2/V3 → write common prefix `{tag,{1,0,uuid},name,synonym,comment}` plus the
  target spec's tail, using explicit defaults;
- unknown target → error;
- values/sections not representable in the target tail are dropped by
  projection (for example added values when targeting V2); no private
  downgrade logic is needed.

### V4 variable layout in 8.5.4 descriptors

V4 is not a fixed 11-member layout. Its length is:

```text
fixed fields 5 + 2 (belonging, N) + 2*N + 1 (extendedUuid) + 1 (M) + 3*M
             + 1 (K) + K + 1 (action)
           = 11 + 2*N + 3*M + K
```

Observed extension samples include 11-member native headers (`N=M=K=0`),
15-member adopted `CommonTemplate`/`Language` headers (`N=2`), 21-member
`Configuration` headers (`N=5`), and a 30-member adopted `CommonModule` header
with `K=1` (`ManualCheckProperties`).

The writer emits V4 for profile `V8_5_4` (or when `WriteTarget::V4` is
requested), carrying the manual-check list and the action enum in the tail.
When compiling XML 2.22 descriptors, `descriptor_for_dialect` maps XML
`CheckedManual` property states to the `K` list and maps
`<ActionOnConfigurationObjectMissing>` to the trailing code. Older targets use
V3 and drop the V4-only fields by target projection.

## 11. Platform behavior during revision upgrades

Observed platform (8.3.27.2170) behavior:

- **XML → fresh configuration → CF**: XML 2.20 loaded into a fresh
  configuration writes CF headers in canonical V3:
  `{3,{1,0,U},Name,Synonym,Comment,0,0,<nil>,0}`. Legacy pairs are lost; the
  platform prints nothing for them in XML.
- **Direct CF → CF load/dump**: the platform may preserve an older header
  revision (V1 or V2) when simply loading and dumping the same configuration.
  Do not assume CF→CF always canonicalizes to V3. Canonicalization to V3 is the
  target-writer behavior when writing for a current configuration.
- **Record layouts and payloads are independent of the header revision.**
  Migrating V0/V1/V2 to V3 changes only the md-header. For example, a StyleItem
  color payload stays `{"#",9cd510c7-abfc-11d4-9434-004095e12fc7,2,{3,0,{0}}}`
  and a record tag `{3,0,...}` stays unchanged.
- **Legacy property states are not exported to XML**: platform XML has only
  Name/Synonym/Comment and record-specific properties. After XML round-trip
  the header tail becomes the canonical V3 default.
- **Configuration wrapper** `{0,{<header>}}` is part of the record layout; it is
  preserved structurally and is not a header revision marker.

## 12. Edge cases and fail-closed rules

The following are rejected:

- an unknown tag, an unknown V4 action code, or malformed counted lists;
- V0 with current identity `{1,0,U}` or any tail fields;
- V1/V2/V3 with an identity forbidden by that revision;
- malformed identity (wrong arity, member 1 not `0`, bad UUID);
- non-string name/comment, malformed localized synonym or count mismatch;
- wrong property/added-value counts, short payloads, trailing fields;
- unknown property state or state `4` on an unrelated property;
- conflicting property states or added value for an uncontrolled property;
- `Native` header carrying extended object, property states or added values
  after canonicalization;
- writing V0/V1 or any unknown revision;
- writing V3 with malformed values.

A Configuration wrapper must not be confused with a V0 raw header: only a
two-member `{0,{...}}` is a wrapper; a V0 header has at least five members.

## 13. Evidence

### Code and tests

- Declarative revision table and class model:
  `crates/ibcmd-format-schema/src/md_object.rs`
  (`MdHeaderRevision`, `HeaderIdentityPolicy`, `HeaderSection`,
  `MD_HEADER_REVISIONS`, `MD_OBJECT`, `STYLE`).
- Canonical codec: `crates/ibcmd-ir/src/md_header.rs`
  (`MdObjectHeader::decode`, `decode_with_revision`, `encode_to`).
- `MdHeaderRevisionSpec::fixed_arity` in `ibcmd-format-schema` counts the
  fields when all counted lists are empty. Nonempty lists carry additional
  entries according to their counts. The attribute body schema locates
  the header of a register field.
- `crates/ibcmd-ir/tests/md_object_revisions.rs` covers these cases.
  - V0 raw form header and Configuration wrapper;
  - V0 inside a schema-driven tuple round-trip;
  - V1 with legacy pairs (both identities) → V3 defaults;
  - V2 native with legacy pairs dropped; V2 adopted defaults;
  - V3 adopted round-trip; V3 → V2 drops added values;
  - NIL extended UUID identity mapping;
  - malformed/unknown headers fail closed;
  - legacy revisions are decode-only;
  - Style pilot fields and transient `style`/`suppressObject`;
  - V4 variable headers: native, adopted with `N`, `M`, and `K` lists,
    action enum round-trip, V3 projection, and profile-selected write target.
- `crates/ibcmd-ir/tests/simple_flat_mdobjects.rs` constructs `CommonTemplate`
  rows with record tag `5` and header tag `4`, and exercises 8.5.4 Role
  revision 6 with a V4 header. The XML and EDT codec tests use synthetic V4
  fields to check projection.
- Extension CFE samples in `crates/ibcmd-dump/src/mssql_dump/extension/` and
  `src/extension/build.rs` tests cover XML 2.22 `ActionOnConfigurationObjectMissing`,
  `ActionOnConfigurationExtensionChangeError`, `CheckedManual`, and V4 header
  round-trips.
- Unit tests in `crates/ibcmd-format-schema/src/md_object.rs`:
  revision table completeness, Style inheritance/transients, schema revision
  projection.

### Sanitized platform sample matrix

Local validation over supplied configuration samples of four platform eras
(private `.cf`/XML files were kept outside the repository and removed after
checks):

| Sample generation | Header layout observed | Count | Result |
|---|---|---:|---|
| V0 sample | `{0,{0,0,U},Name,Syn,Comment}` | 85 headers | all decode to canonical V3; 0 mismatches after platform rebuild |
| V1 sample | `{1,{0,0,U},Name,Syn,Comment,0,N,pairs}` | 85 headers (79 `N=0`, 6 with state pairs) | all decode; legacy pairs dropped |
| V2 sample A | `{2,{1,0,U},Name,Syn,Comment,0,N,pairs,<nil>}` | 85 headers (79 empty, 6 pairs) | all decode; 85/85 compare with platform rebuild; 0 mismatches |
| V2 sample B | same V2 layout, newer record versions | 85 headers | same result; 0 mismatches |
| V3 sample | `{3,{1,0,U},Name,Syn,Comment,0,0,<nil>,0}` | 85 headers | all canonical; 0 mismatches |
| V4 sample (8.5.4) | `{4,{1,0,U},Name,Syn,Comment,0,0,<nil>,0,0,3}` plus variable adopted tails with `K` and action | 6-role configuration and extension CFE samples | all decode/export; 6/6 CommonTemplate XML identical to reference, Role revision 6 retained |

Platform XML round-trip evidence (StyleItem; private UUIDs omitted):

```text
V0/V1/V2 brace body -> our canonical header -> our XML  == platform XML: true
platform XML -> our brace (fresh 2.20 configuration) == platform new brace:
    tree:  true
    bytes: true
```

For the V3 sample, direct platform CF rebuild also already matches our V3
output (tree and bytes). For the V1/V2 samples, direct platform CF→CF reload
preserves the old revision, while XML load into a fresh configuration writes
V3; our target writer produces V3 and matches the fresh-configuration result.

### Revision evolution observed across platform generations

- V0 → V1: identity stayed `{0,0,U}`, tag `0` → `1`, and a tail
  `0,N,pairs` appeared (79 empty; 6 objects with legacy pairs).
- V1 → V2: identity became `{1,0,U}`, tag `1` → `2`, extended object UUID
  appeared at the end (`<nil>` for ordinary objects); pairs remained legacy in
  ordinary headers.
- V2 → V3: tag `2` → `3`, legacy pairs disappeared from ordinary headers,
  added-values count `M=0` appeared; all ordinary headers became
  `...0,0,<nil>,0`.
- EDT xcore comparison over versions 2020.1–2026.1 confirmed that `MdObject`
  fields (`objectBelonging` from the beginning, `extendedConfigurationObject`
  from 2020.3) and `Style` transient fields (`style`, `suppressObject` from
  2022.1) are the semantic basis for this model; concrete metadata classes
  inherit the header rather than declaring a flat copy.
