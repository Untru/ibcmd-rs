# Initial command group caches

Initial CommandGroup publication now derives the registry, native command
properties map and HelpProps from the verified complete descriptor in the
closed source context. The existing typed descriptor compiler supplies the
category, representation, picture and localized tooltip. The schema-owned
cache vocabulary supplies the wire property IDs and typed value classes;
the existing UUID hash iteration model supplies the map order. There is no
physical-table or DBNames consequence from the group itself.

## Native isolation

With the same public auxiliary input fixed, the independent group-only and
group-plus-command, filter and external-data-source cases completed on
8.3.27.2214 and 8.5.1.1529. Manifest SHA-256
`87ca22eec852a5d1fafb305372351d2697845501f3861b76f9667420a0613ef8`.
The group-only addition changes exactly registry, HelpProps and command
properties; it leaves all thirteen other SI rows, names and schema unchanged.
The separate group-property cohort adds native picture by standard code and
by declared CommonPicture UUID, category FormNavigationPanel, Text and
PictureAndText representations, and a bilingual localized tooltip. Both
profiles passed native import/apply/readback (manifest
`e84d1e3df46173047aa76171242c71265e38993c976f291a702e8f6572fb6a47`).

The first permanent test demonstrated the unsupported CommandGroup refusal
(`7be5790b59d3b4253912a0b89ef99ae8bee049278010e0224541e128279d7b2b`).
The initial implementation produced exact command properties but exposed an
actual HelpProps ordering difference on both profiles
(`25000a74bf0bd6a536f0d13f9a7b63a7dc33716f32c59f0fd3ad4cf6e12dde5a`).
The complete native hash insertion analysis shows the group property owners
enter **after common forms**, before owned forms and global properties,
not at their registry order position. A permanent order check failed before
that change (`be2d1794a54d92ce98510983c863accb351ef91d7268c95ac7892ea5dfecdedd`)
and passed after it (`728a4946bac477e185c29a563b646db420acfc60b0a5e5899c538748178a99e3`).

## Complete raw replay

| Reference input | Result | Replay SHA-256 |
| --- | --- | --- |
| Group-only, 8.3.27 | 16/16 SI exact | `72f75d37100bbe4510855406999531038af5609f5cb7db2d48e437fbc6aaa6fe` |
| Group-only, 8.5.1 | 16/16 SI exact | `e3f1ac45e30553ee7dbe6fc9037e1a2563a5da8ba9d3764902e8a064743490eb` |
| Extended group properties, both | 32/32 SI exact | `7bce019bf629d8ba1da9f175604e6cdbf4bce6496fd72a2b47846ec9fc02a995` |

All four cases match promoted CONFIG, raw DBSchema, DBNames, the actual
emitted names/version publication contract and absence of new generated
records. Re-running the prior fourteen valid generated-type stages with the
new names-publication check also matched all 224 SI rows and service row
transitions; the original malformed native versions count remains refused.

The final tests exercise six and eight group owners on both profiles,
native-exact command-properties hashes, explicit HelpProps order and values,
unchanged surrounding caches, extra descriptor fields and an unrepresented
picture identity. The established no-asset envelope is preserved. The
explicit opaque picture fallback is not admitted until its ownership/wire
semantics are measured; this is an unfinished class, not a claimed platform
limitation. The physical-adapter policy increment is one new production
file with one exact `0:` reference-classification occurrence; no existing
baseline record changed.

Final `cargo test --locked -j1 -p ibcmd-restructure-engine --test bootstrap`:
70 PASS (`46040c951eb47f0d2b41335717505a31eb2bb467d64d0e52bba4479113d6c4d2`).
Affected libraries (restructure, engine and schema): 372 PASS, one existing
opt-in ignore (`4277e939edc8feb6006df24ba9b95517a47b47039a7e13c044c6f9487544728a`).
All-target Clippy, policy and pinned strict OpenSpec pass. The frozen replay
recompiled after the final source classification change and reproduced all
seven report hashes byte-for-byte.

CommonCommand, FilterCriterion and ExternalDataSource remain separate work.
This evidence is not full native-free CLI or full #817 acceptance.
