# First Enumeration and typed initial rows (#889)

The frozen historical design (`f7ee39ff4:openspec/changes/replace-native-configuration-operations/design-initial-seeded-relations.md`)
and native planner replay (`899d91809:openspec/changes/replace-native-configuration-operations/evidence/initial-enum-planner.md`)
describe independent empty/nonempty and mixed Enumeration references from
8.3.27.2214 and 8.5.1.1529. File native snapshot receipt SHA-256
`17d3fe6a193ce09afb34f8459718b305e1b874d22314d73b7d7a471df9c649be`;
native SQL receipt SHA-256
`4820f7155c0cdc89096199b110a4d958f0590280af49528287f5e4be54b6d867`;
planner receipt SHA-256
`f5c4a01bb47369227619b4c687b3c9bf1b3c80f04679dadc4281079dde91305f`.
The earlier incomplete native MSSQL 8.5 XML import is specifically not a
successful oracle; the measured native CF load supplies its reference.
Those measurements are historical, not fresh execution of this candidate.

The shared initial-row model retains the exact table identity, fields and
indexes and validates every typed row against the whole definition. First
Enumeration plans seed only UUID reference bytes (native order `[8..16],
[6..8], [4..6], [0..4]`) and nonnegative decimal `N(10,0)` ordinal, in
descriptor order starting at zero. An empty Enum remains a real complete
table definition, not evidence of an omitted owner. The standard owner
allocation already introduced by #886 is retained: main Reference and
Document names precede Enum names and all members follow main names. Enum
value identities are recorded in the existing service caches, not assigned
DBNames table numbers.

The current executors must consume the typed groups in their existing
transaction/atomic File generation, and bind exact postimage rows before
completion. Preserve held source/stage, retained metadata and application
preimages, profile checks, current no-op behavior, and existing recovery
refusal for changed or unproved records. Do not merge the historical broad
MSSQL publication/recovery rewrite `cd4b467e7`; transplant scoped consumers
from `1e68da573` only after comparing the current executor. No other seed
families, owned Enum forms or unsupported assets are admitted by inference.

Verification uses independently generated small Enum-only and mixed File
fixtures, actual own XML and CF create/import or load/apply/export/repeat,
exact typed records/indexes and preserved unrelated records on both builds,
and synthetic SQL protocol/postimage controls. No new native process or live
SQL run is part of this increment; issue acceptance remains bounded to the
evidence actually obtained.
