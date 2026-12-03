# Native extension creation descriptor plan — 2026-12-03

This is an offline analysis and typed default-descriptor implementation for
#817; `config extension create` remains refused. No new native run, database
mutation or full configuration was needed. It reuses the small frozen native
File/PostgreSQL/MSSQL controls from the
[registry query receipt](native-extension-registry-queries-20261203.md),
both 8.3.27.2214 and 8.5.1.1529. Their original hashes identify the exact
inputs; the retained native File images still have the recorded SHA-256 after
the analysis. The controls were native `config extension create` with explicit
patch, add-on and customization purposes and a name prefix, on separate
empty main infobases, followed by read-only list/info and a patch flag edit.

## Exact physical observations

Each resulting image has three active extensions, nine CAS rows and no
prepared or next-generation extension rows. For the six independent images:

- 54/54 physical CAS names are the SHA-1 hex of the packed payload.
- 18/18 `configinfo` manifests have two logical children, their root
  Configuration descriptor and a new own Role descriptor (no Rights
  sidecar). The manifest digests bind both children to their actual logical
  UUIDs, and all active registry roots name exactly those manifests.
- 18/18 native command generation IDs in stdout match the active packed
  `configinfo` SHA-1, including the separately retained initial patch query.
- The manifest format is 80327 or 80501. **All eighteen manifests have
  a distinct opaque 64-byte identity descriptor**, not an empty descriptor.

All four SQL images show the same complete persistent-row census after
the creates and subsequent flags update, relative to their empty native-free
bootstrap (72 captured tables each, unchanged physical SQL catalog):

| Relation | Rows before → after |
| --- | ---: |
| `_DbCopiesInfoBaseUse` | 0 → 1 |
| `_ExtensionsInfo` | 0 → 3 |
| `ConfigCAS` | 0 → 9 |
| `Params` | 6 → 8 |

No other persistent SQL relation changes. The two extra Params rows are
the platform's opaque `.ui` licensing records; `ibparams.inf`/`locale.inf`
also change. The DB-copy description is local native service information.
The final File images have nine CAS rows, three registry rows, eight Params
rows, one Files row and an empty DB-copy relation. The File query campaign
did not retain an empty full-row snapshot, so no File before/after service
state transition is claimed. Existing policy is explicit: never create or
alter platform licensing records (`docs/apply/own-apply.md`). Do not emulate
those side effects or silently ignore other unclassified ones when admitting
a live creation request.

New registry entries have empty Version/profile, active/safe/unsafe enabled,
infobase scope, local empty master and disabled distributed-use, confirmed by
native info before the flag edit. Explicit purposes have native stored codes
0/1/2; the order in the three sequential creates is 1/2/3. The measured
envelope metadata contains a base-shared v4 UUID and an empty member list;
that UUID did not match another visible persistent SQL row. Backend epochs
are different: PostgreSQL's newly published rows have `_version=2` and the
inner prior version `1` (updated patch `3`/`2`); File's measured inner
counter has the big-endian leading values 3, 5 and 8 with a zero low half,
and separate native physical record-version pairs. MSSQL's stored rowversion
and the inner prior counter differ. These witnesses classify the physical
encodings; they do not establish a safe first-entry UUID origin and universal
epoch allocation algorithm. Scope/separation, distributed and named/unsafe
security state changes remain separate commands. The measured `create` syntax
requires name and prefix beginning with a letter; `--synonym` accepts NStr
format, and purpose is optional in help but was explicit in every control.
The supplied nonempty prefixes actually leave both persisted root prefix
coordinates empty in these particular empty-main controls. Do not infer a
default purpose or general prefix/synonym behavior.

## Complete normalized descriptor witness

The root shape is V68 on 27 and V76 on 1529. All eighteen roots have one own
default role `ОсновнаяРоль`, a hidden default-language v4 identity but no
Language row, and seven independently generated contained-object IDs.
The root owns an Extended property state for DefaultRoles (state 3, not
Controlled state 2), a PlatformApplication purpose, Taxi and enabled default
mobile capabilities Biometrics and OSBackup. The 1529 root includes the
measured dialog/migration defaults. New Role descriptors have the three
private members `0,0,0`; ordinary metadata role compilation continues to
write its prior `1,0,0` representation. The native root footer has the
measured unsigned tag/pair and volatile signed i32 stamp.

To independently normalize the raw witnesses, inflate each packed root/role,
parse its entire brace tree and replace exactly the ten dynamic identities
in the order: root, module group, remaining six contained objects in native
section order, role and hidden default language. Each gets the synthetic v4
identity `00000000-0000-4000-8000-0000000000NN` (NN = two-digit hexadecimal
ordinal 01–0a), including all its references. Replace the root name with
`CreatedExtension` and the known volatile unsigned footer with the existing
bare unsigned footer, leaving the purpose, all other fields and all class
identities unchanged. Native canonical serialization was already byte-exact
for 18/18 roots and 18/18 roles before normalization. Retain the UTF-8 BOM and
native CRLF before nested lists. The resulting complete root SHA-256 values
are identical between all three backends for each purpose/profile:

| Build | Patch | Customization | Add-on |
| --- | --- | --- | --- |
| 8.3.27.2214 | `7d4173c0bfb36ad260af86de5000f031b9e18739cd179495c26c04b282b2f2f3` | `393f06ffa34bd3238527aeedbc517ea44ea1f902885027280ffe0a1496a04dff` | `501d2483a932772ba710e5b9c8555f94a3aeff573415b9bc229c31e86a692dc4` |
| 8.5.1.1529 | `6fad7a048639b80ab13ba76927838e60b255b9849d4a57617ea0a25febca333f` | `326dd02c923bf8284a28a1d8cacb0c807dd7635ce5ab0bda68ebc2a1da8f1060` | `7317cdc0fa924227f237c661876bac8e1ee9524cbbc688241797ab36e6551c2d` |

All eighteen normalized Role hashes are
`c38fe14e5b57752c0c19c4382dbc368ee4408f1896dbc13b76e54b9e05f3c9d7`.
These hashes describe synthetic normalized object descriptors, not raw
application data. No raw native record, copied opaque identity or signed
manifest is committed.

## Implemented checkpoint and limits

The pure `create_default_extension_descriptors` planner builds the existing
ordinary typed Configuration/Role codecs from a closed generated object index
and typed in-memory tree; the source resolver has no files and refuses reads.
The three measured extension-specific root coordinates are schema-owned.
It emits just the new Configuration and Role descriptors, using ten distinct
fresh v4 identities, explicit measured profile/purpose and validated name.
It rejects duplicated/reserved identities, invalid names and unmeasured
profile selection, and produces no native executable or database call.

The original independent source-only CFE compiler creates an empty unsigned
descriptor. `docs/extensions/parity.md` records native file export of those
own CFE files on 8.5.1.1150 (997/997 source paths/bytes) but explicitly not
database import/activation. In the later native 27/1529 version-update stage
controls both actual new manifests carry a different opaque 64-byte descriptor
from the original active manifest. There is no proof here that an unsigned
new active CAS graph is accepted by the platform. Therefore no active
registry encoder or File/PG/MSSQL transaction route is enabled. The next
controlled step must establish native read/load/activation and subsequent
update behavior for the unsigned generated artifact, plus exact protected
registry ID/epoch/preimage and ancillary service semantics. A source export
comparison alone cannot justify mutating a database.

Regression: at test-first commit `01b8d5df`, the ordinary root writer differs
on V8327/Patch (`94c47e24…` versus `7d4173c0…`). The final descriptor matrix
passes all six profile/purpose hashes and the role hash; additional tests
rebind a newly generated Unicode-name graph and refuse invalid identifiers,
duplicate/reserved/non-v4 identities or an unmeasured profile. The fixture
submodule is initialized at its unchanged tracked pin before full crate tests.

- `cargo test --locked -p ibcmd-metadata-model -p ibcmd-schema --lib`: 110 + 138 passed, zero failures.
- `cargo clippy --locked -p ibcmd-metadata-model -p ibcmd-schema --lib -- -D warnings`: passed.
- OpenSpec strict validation and physical-adapter policy: passed. The
  baseline has exactly one new file inventory with zero occurrences; every
  old file entry is unchanged.
- Enclosing full CLI/CI and native creation acceptance remain open. No
  runtime command route or existing write admission changed in this slice.
