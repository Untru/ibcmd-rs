# First-publication shared Consts reservation for WebSocket clients (#817)

Measurement date: 2026-12-03. Separate from the predefined WebSocket row
seed, the native platform reserves the nil-UUID `Consts` DBNames entry
once when the configuration declares a WebSocket client. It does not
create an application storage relation solely for that reservation.

## Negative and positive native controls

Six compact reference-only runs, both 8.3.27.2214 and 8.5.1.1529, use
the same generated empty root, a single nonpredefined WebSocket client,
or its predefined counterpart. For every run creation and staging retain
the fresh 52/52 DBNames header/entry count. First native apply and repeat:

| Root | DBNames max/count | New nil `Consts` entry | `_WebSocketClients` rows |
|---|---:|---:|---:|
| No WebSocket client | 52/52 | none | 0 |
| One nonpredefined WebSocket client | 53/53 | 53 | 0 |
| One predefined WebSocket client | 53/53 | 53 | 1 |

The measured rule is a nonempty declared WebSocketClient metadata
collection; it is independent of `Predefined`, the runtime row seed, and
the number of new physical relations. Empty roots and standalone
WSReference controls must not be changed. The six-reference manifest
SHA-256 is
`7bcd731624b9785a1935dd88d18f4ca3afbc99109c7fec0c7e50b25d46eb36cf`.

## Replay before and after the fix

The permanent bootstrap regression at `5b306d1f533d5b8b85e4df46e1651a9910d8bf1b`
failed on 52 instead of 53 for a standalone nonpredefined client. The
implementation at `c4ab74e15a4645412fd97d0e4756583fbf8b5544` binds the
schema-owned collection predicate to the existing first allocation path.
When other physical owners already reserve the constants name, their
numbering and physical definitions are unchanged. The test also exercises
mixed generated physical owners, exact empty-root behavior, both
predefined flags, and publication of DBNames plus DBNamesVersion.

The ignored `native_first_dbnames_and_schema_witnesses` integration test
replays 16 immutable generated native stage/applied File reference pairs,
with an explicit manifest supplied through
`IBCMD_TEST_NATIVE_FIRST_NAMES_WITNESSES`. It validates each file hash,
copies each witness before opening a write session, calls the shared
portable first-publication planner without native ibcmd, and compares
complete logical DBNames and DBSchema bytes to the native applied state.
No original database is modified; this is a plan-replay proof, distinct
from the actual CLI backend matrix for predefined WebSocket seeding.

| Witness family, both profiles | Cases | Before | After | Native DBNames max/count |
|---|---:|---:|---:|---:|
| Empty root | 2 | 2/2 | 2/2 | 52/52 |
| Nonpredefined WebSocket client | 2 | 0/2 | 2/2 | 53/53 |
| Predefined WebSocket client | 2 | 0/2 | 2/2 | 53/53 |
| WSReference only | 2 | 2/2 | 2/2 | 52/52 |
| DefinedType only | 2 | 2/2 | 2/2 | 53/53 |
| SettingsStorage only | 2 | 2/2 | 2/2 | 53/53 |
| Scalar constants | 2 | 2/2 | 2/2 | 77/76 |
| Current combined public Coverage, fixture pin `5c77f42b` | 2 | 2/2 | 2/2 | 590/472 (27), 617/494 (85) |
| Total | 16 | 12/16 | **16/16** | |

DBSchema was byte-identical in all 16 cases before and after, including
the four initially missing DBNames reservations. All twelve previously
matching DBNames images retain their exact digests. Full Coverage DBNames
digests remain
`1ebbb66cd02613168057420c3042801d6f8272ee9ca9161f9f16b7c32f993411`
(27) and
`e5b9767b5d488e32346917df47055e72365bdd392e4f44ef915e2137024b9afb`
(85).

| Evidence | SHA-256 |
|---|---|
| 16-case verified reference-list manifest | `b545a001c18399b5228c6f96703dd1ad65508cc6cf495e8eb0a8a989de6aa7ec` |
| Before-fix replay, four expected failures only | `7116b9d96c4ee17db94673c2d19cdef4d5e624c30ed274ec6b26efe2e174d932` |
| After-fix replay, all sixteen exact | `5ead5e749103af2bf975178362a7f67c1e72aab6d4d019f91b245bc5958c9a8c` |
| Full bootstrap suite, 195 passed | `31bc484c4547ad49c551f572bf8398ae7dfda6656aeba2cc9533723f2bfcd738` |
| Affected schema, restructure-engine and config-apply all-target clippy (`-D warnings`) | `2a34b295279d8b6097a98890baf6401f20288842de4b3469abb82a214a134f21` |

The default physical-adapter policy guard and its self-tests both pass;
no new guarded literal allowance is required. All observations, source
files and native images are generated public controls, and no raw images
or machine-local reference paths are included in the repository.
