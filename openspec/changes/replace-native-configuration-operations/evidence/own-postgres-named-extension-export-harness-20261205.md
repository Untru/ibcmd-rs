# Named PostgreSQL extension export — own-only live harness

`tools/own-pg-named-extension-export.py` prepares task 7 of the
[named PostgreSQL extension export design](../design-postgres-extension-export.md).
This is a live *harness*, not a live result. No PostgreSQL mutation, native
executable, source export or build was run to prepare it.

## Independent expectation and admitted witness

Reuse the frozen synthetic native PostgreSQL registry captures, both
8.3.27.2214 and 8.5.1.1529, through `own-extension-update-pg.py`'s pinned
index, manifest, snapshot, row-census and per-CAS validation. The captured
raw graph has exactly three independent manifests, nine CAS rows and no
prepared state. The
[descriptor analysis](native-extension-create-descriptors-20261203.md)
independently establishes the descriptor and collection shapes, names,
purpose and controlled `DefaultRoles` property. The harness reads only
the immutable synthetic graph; there is no reconstruction or restamping.

For each extension, the manifest maps exactly two logical child identities
to their packed SHA-1. The root descriptor's complete child-collection
census contains one own Role and no other objects. The role descriptor is
the measured simple own role `ОсновнаяРоль`, with no Rights sidecar. That
binds all known hierarchical source members:

- `Configuration.xml`: root UUID/name, all seven contained-object UUIDs,
  adopted-root purpose (`Patch`, `AddOn` or `Customization`), true keep
  mapping, empty prefix, compatibility and dialect for the exact captured
  profile, Russian script, empty localized/header properties (including
  two 8.5 captions), the typed `Role.ОсновнаяРоль` DefaultRoles reference
  and the sole Role ChildObjects entry. No other child/property block.
- `Roles/ОсновнаяРоль.xml`: manifest Role UUID, name, empty synonym/comment;
  no adopted-object fields or additional blocks.
- `ConfigDumpInfo.xml`: correct XML namespace/version and Hierarchical
  format, exactly the two logical metadata names/UUIDs and exact packed
  SHA-1 versions from the original manifest. The manifest itself is not a
  source asset.

No native XML trees for these exact twelve descriptor children were retained.
The harness checks semantic identities, fields, actual namespaces and
complete file/directory membership from the independent captured descriptors;
the receipt includes output SHA-256 values for traceability but **does not
assert native XML byte parity** or prove a source import roundtrip.

## Future live matrix, one small owned DB per profile

Seed the original captured graph only in the exact fresh owned PostgreSQL
target via the already reviewed seed routine, without editing metadata,
envelopes, epochs, licensing records or any other relation. The suite uses
only the sealed candidate for configuration operations. Initial `CoverageListPatch`
is inactive in use and distributed, both peers are local. Explicitly refuse
selection of the distributed patch; export the two other named roots while
that unrelated distributed row remains. Then use the existing ordinary own
`config extension update --name=CoverageListPatch --used-in-distributed-infobase=no`
route, checking the complete expected transition, including unchanged CAS
graph and inactive flag. Export the now-local stored image without enabling
the extension. Both absent and existing empty output directory publication
paths are exercised. No activation, authentication or licensing bypass.

Every command reads a complete before/after persistent row and physical
catalog census, including scoped catalog identity, and requires no changes
for export. Negative tests also require exact exit code and published
diagnostic: selected nonlocal row, absent name, occupied output retaining
the sentinel untouched, and missing selected manifest CAS row. The latter
removes exactly one identified record in the owned target, proves the
controlled difference, runs the refusal, then restores the original raw row
and proves exact restoration. Outputs must remain absent/unmodified and
the physical/census identity must remain exact. This does not measure
prepared generations, bundle/all-extensions, named extension writes or
larger adoption graphs.

## Reproduction and cleanup

Prepare the exact sealed clean production candidate and SHA-256, then run
the command from the repository. Default invocation is read-only preflight
(hashes, build-info, immutable graph witness and free-space reserve); it does
not create a run directory or contact SQL. Append **both** `--execute` and
`--confirm-owned-targets` only when an authorized live slot is granted.

```powershell
python -B tools/own-pg-named-extension-export.py `
  --binary '<sealed ibcmd-rs.exe>' --binary-sha256 '<64 hex>' `
  --commit '<40 hex>' --profile 8.3.27.2214 --profile 8.5.1.1529
```

The live runner creates a unique F-lab case root and checks reserve plus
peak space and exact owned PG database/catalog/physical identities; only
ordinary authorized PG transport; `PATH` and native discovery environment
removed for candidate invocations. It records each output path, hash,
result and full snapshot digest, and cleans the exact owned output in
`finally` even for failed or interrupted export when its original deletion
identity is bound (the previously created destination or the successfully
validated publication). It checks that identity through inventory, process
guard and the actual deletion, and verifies absence. Unknown/replaced
outputs and all unexpected production staging siblings are blocked and
accounted by exact path, size where safely measurable, and reason; a new
UUID-shaped stage name is not an ownership witness. No stage is re-adopted,
and final prune skips exact blocked lexical paths and containing parents
before resolution. The inherited SQL and disjoint scratch cleanup
checks drop custody, active connections, physical identity, reparse points,
lost cleanup and free space; no next profile runs after a failure or
unconfirmed cleanup. Immutable witness hashes are rechecked after each case.

Offline verification command (no databases or output trees, `-B`):

```powershell
python -B tools/test-own-pg-named-extension-export.py
```

The first run was red because the new runner module did not yet exist.
Independent review added failing-first controls: fifteen invalid XML
subcases were previously accepted (`RuntimeError not raised`); unknown
staging/changed output identity cleanup was not bound. Eighteen offline
checks now pass: both profile witnesses, all purpose roots, graph corruption,
complete source sample, missing/extra membership, incorrect properties,
identity, CAS version and QName namespaces, exact refusals, non-whitespace
mixed content/tails, arbitrary attributes, comments, processing instructions
and non-UTF-8 source (a genuine XML declaration is accepted). Cleanup
controls bind the original publication identity, refuse identity changes
before or during inventory, require verified absence, block new stages
even with a valid generated UUID name, refuse traversal of links for size
accounting, and prevent final prune from re-adopting a blocked path or
its parent. No bytecode cache, temporary tree, database or raw witness
copy was created. Final offline test cycle free-space samples (bytes):
C 40,030,674,944 → 40,030,740,480; E 339,062,132,736 → 339,062,132,736;
F 266,766,508,032 → 266,766,508,032. Other tasks concurrently use these
shared disks; the offline runner created no disposable resources. The clean
source-only worktree remains for integration, not as a build/cache scratch.
## Live result — 2026-12-05

The candidate was rebuilt from clean `b6d7672a6dafe93e3dc9044085105aa591de945d`
with an explicitly embedded source identity, `dirty=false`, binary SHA-256
`6917c07b77063c391f393fbd985379175a63e575a5efe297bc326fd909b2dc60`.
The own-only live harness SHA-256 was
`c8a5e779e39b1699dccb13efcd12d6ca239977e9bba0210940a3b99b6b127419`.
Each sealed candidate ran with native executables unavailable. The separate
local PostgreSQL databases each used about 10.7 MB. Both profiles passed
three complete named exports and four refusals, including exact CAS control
restoration, unrelated distributed entry, absent name and occupied output.
Full before/after SQL snapshots were unchanged for each export. Each tree
had exactly three source files (Configuration, Role, ConfigDumpInfo), and
the complete independent descriptor/graph expectations held. There were
zero native invocations, no scratch retained, both owned databases dropped
and absence verified. The exact receipt hashes were independently read back:

| Platform | Lab manifest root (under `F:/ibcmd-autonomy-817`) | Manifest SHA-256 | Case SHA-256 |
|---|---|---|---|
| 8.3.27.2214 | `own-pg-named-extension-export-16444ca6185346eda3f92430982e8a1f` | `24f78578631ecd58226270cde8ad799ba8272b307ad86a21d4575f81e850aef6` | `34261e5623883d6d4c9120bd1200acf71948135b1cc4f3b8cdc69044fd56cbc6` |
| 8.5.1.1529 | `own-pg-named-extension-export-234aa55be61b4c649ccc12391ba2ccea` | `24064fcdef2f298139a2984cff173afe453af7cef86e802b1d330d6b3259da6e` | `d9d49645ab685a3c6668987e8fd45c78efc7f09a399fa9ea21c461685c4b207f` |

The runtimes were 29.99/31.40 s. Immediate cycle cleanup removed
7,172,672/7,175,028 bytes; each database was 10,729,151 bytes and dropped
with verified absence, final scratch manifests report `complete=true`,
`retained={}`. Free space on F after each database cleanup was
264,633,233,408/264,644,935,680 bytes. This closes the scoped local settled
named PostgreSQL export increment, not prepared/batch, SQL import, remote
or native XML byte parity. Those contexts remain open.
