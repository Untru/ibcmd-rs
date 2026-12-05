# Retained owner Help history: dynamic continuation and exclusive fold (MSSQL)

The two exact native builds (8.3.27.2214 and 8.5.1.1529) were independently
measured on the small clean-room Help fixture. Each staged backup is about
7.11 MiB. No typical configuration, customer source or native executable is
part of the committed evidence.

Native receipts:

- 2214: `b9e107f038a146a6162583d2498ef3ad8506ba2bcfe01e294b21443f66b6b882`.
- 1529: `43a91387b9f124ad4687d36cfaa80aa67b1fff1977fc7ffe8e91e9ed626c30b7`.

After a first Catalog Help force publication, native selected import stages a
second real Help body change on the same Catalog, then a third on another
retained Catalog. Each stage contains the owner descriptor companion,
typed Help body, root, version and versions. Each generation adds exactly
three CONFIG aliases, sixteen Params SI aliases and advances the two bound
markers. Previous aliases remain physically identical; ordinary SI payloads
and unrelated Params are unchanged. HelpProps aliases may differ from the
ordinary HelpProps but must be the logical effective source-derived value.
Every other SI alias is an exact raw copy of its ordinary preimage. Native
renews all sixteen SI map GUIDs and only the map Modified header.

For consecutive native invocations sharing the warm data directory, all six
master streams renew Modified and preserve Creation, including streams
whose payload does not change. The second same-owner generation retains
all master payloads; the next other-owner generation invalidates affected
documents in both languages. This differs from the separately measured
cold first-generation header policy. An exclusive apply on an empty stage
is an exact no-op even with three pending generations. A selected real
Document Help stage applied exclusively folds prior aliases oldest first,
publishes the current staged rows, removes both histories (all Config/Params
aliases and markers), renews all sixteen ordinary SI cache headers and the
six master streams' Creation and Modified. The latest promoted
configuration alias retains its complete original physical header.

Before implementation, the previous sealed first-generation executable
refused both continued force and staged exclusive fold on both profiles.
Every complete SQL snapshot was unchanged after refusal:

| Profile | Continuation RED receipt | Fold RED receipt |
| --- | --- | --- |
| 2214 | `6afe08f0e47e46ede89f77538b3f2edf41a29b0d85cd700aad874f104cd02852` | `96589e4478d29739e391135625dcb5113088ef1beb7672fde8e05d836429eb24` |
| 1529 | `05fb84c1347985c95bc8fa7958ec6f6e54f1a1ac7689c6193bf422885914053f` | `75d45499d8e0e273709939ea4b0b62d2979cbc916e791457efc0431dbb837621` |

## Scope and safeguards

The continued/folded path is not unrestricted dynamic publication. It
requires the exact measured Catalog/Document Help route from the root owner
graph, a real changed complete Help codec payload, unchanged descriptor
semantics, stable physical root/version bytes, and the exact five-row
retained current stage. A changed body unconditionally requires exactly one
nonnil version entry in each effective map and distinct old/new version
UUIDs, even when no master index document binds that body.

The history is projected oldest first; each declared generation must have
one complete typed descriptor/Help/versions alias group with its exact
generation identity, the same inventory and only the paired owner/body and
ordinary service version deltas. The planner reconstructs the expected
effective HelpProps after every prior generation and checks the actual
alias. Every SI collection must be complete, with no other changed raw SI
alias accepted. The legacy pending metadata/collection policy remains
separate. Unknown/mixed history, extension or registration state, new or
removed objects, structural changes or malformed rows still refuse.

The SQL guards bind the full bounded alias inventories and every selected
physical part, including dates, attributes, lengths and hashes, before
publication. Continued dynamic publication writes the new generation only;
it does not rewrite previous aliases. Exclusive publication atomically
promotes Config aliases, deletes the exact validated SI collection roster,
clears both markers, normalizes ordinary caches from the effective Help
projection, and rewrites the master streams and mobile ring. No opaque
platform-controlled .ui record is synthesized or altered.

Recovery of continuation uses the bound prior marker bytes/headers, not a
later capture. For folding, the artifact saves the exact original Config
parts replaced by the stage, prior aliases and markers, and ordinary base
owner rows overwritten by the fold but not present in ConfigSave. The
bound cache and Files preimages include full physical headers. The typed
fold requires changed Config recovery blobs; deliberately discarding those
bytes would make restoration of the overwritten source impossible.

## Sealed native-free replay

Clean commit `44e86a50c5c6684c022b5ae41e13faf22eae6ac3`,
embedded build-info dirty=false; executable SHA-256
`55584622722e4e3afa1b878b0bc6d8d65d19b61d1e60e438e8582a897a4d4ff9`.
The restored stages were verified byte-for-byte against the frozen native
snapshots before the candidate ran. The candidate environment removes
platform/EDT discovery variables and PATH; only the independently measured
native reference used the platform. Each candidate SQL database was a
distinct disposable copy and removed after the receipt was recorded.

| Profile | Control | Receipt SHA-256 |
| --- | --- | --- |
| 2214 | second, same owner force | `90b7b4cca96ccfa48770f9e2d987d6b6a73638235a19ef8fccf5e7838999d8cd` |
| 2214 | third, other owner force | `10286b564ce45677c1691a9fa385502b229243b3ba80b4e6c8c6871969308444` |
| 1529 | second, same owner force | `d5f73c87c003cb5d4f08ea8d966a5a49e54a0ca1bbc55e2175fb8dd3746deb7f` |
| 1529 | third, other owner force | `2df938ae030a10fe408d03f2e5d92f5ae3987cf3d9d06e406a1a55187460637e` |
| 2214 | staged exclusive fold | `9a04bd0f5eca872fc5f11dd18c74aeafaf9891544579063ae72be3cfbb08cf94` |
| 1529 | staged exclusive fold | `94762d41b37c7b2aaaf18483ddce4e77190c51c4181eed297e5b6a0a8de97940` |
| 2214 | empty exclusive no-op | `9ff948ee7d7fd081c1b2a512be7e5c41fde68007685a40cdc34c45880fbf3b0c` |
| 1529 | empty exclusive no-op | `f380122a8146c89ccceb06be723749f7536113f03ec85d9ed8ba577cdcbee55c` |
| 2214 | first Catalog Help force regression | `d7b52642fc09d311ca0f212ea3a53558d3e851bc09e9f379663b28df2e87718d` |
| 1529 | first Catalog Help force regression | `43df7b9d8dbbc3b5b92f9114567ce6da198f7027b96b9d5308e5e78c182cbda9` |

All four continued publications have exact raw Config and all Params alias
payloads and exact markers. All prior aliases' physical headers/payloads
are unchanged, all sixteen new SI GUIDs are fresh/disjoint, and cache map
and master header behavior matches the measured warm native invocation.
All six inflated master payloads match; in each other-owner continuation,
three raw deflate envelopes differ (`userDocs_en.bin`, `userDocs_ru.bin`,
`userVocabulary_ru.bin`) with zero inflated differences. The same-owner
controls have no raw master differences. The mobile ring prepends one
fresh GUID and preserves its tail. DBSchema matches, ConfigSave is drained,
and an empty repeat is the exact complete SQL postimage. Stopped recovery
removes only the nineteen new aliases and restores twelve bound rows
(including two prior history markers). Full SQL snapshot equality to the
previous active/config/service state with ConfigSave intentionally drained
is exact in all four controls.

Both staged exclusive folds have zero raw differences in Config, all
sixteen SI payloads and all six master streams. Four previously aliased
owner rows are promoted with original exact physical headers. No Config
or Params aliases/markers remain. Cache epochs, master headers, mobile
ring and unrelated rows match the measured native semantics; schema rows
match exactly; empty repeat is exact. The artifact contains five replaced
Config rows, sixty-three special rows (all 59 removed aliases/markers
and four overwritten unstaged base Config rows), and twenty-four bound
Params/Files service parts. Stopped restoration of these 92 records
from the artifact alone restores the complete prior SQL snapshot,
including the full three-generation history, with only ConfigSave drained.
Both empty-stage controls preserve the complete native pending history
unchanged. The two first-generation regressions also preserve all earlier
measured raw Config, inflated SI/master, repeat and stopped recovery
assertions.

All 300 config-apply library tests pass (13 historic ignores), affected
Clippy with `-D warnings` and the physical adapter policy guard pass.
This is an apply-stage proof on the exact measured builds; it does not
by itself prove all source-import/EDT staging routes, arbitrary metadata
histories, other DBMS dynamic modes, or client-session behavior.
