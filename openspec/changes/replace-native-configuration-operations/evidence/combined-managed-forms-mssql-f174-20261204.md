# Combined managed Forms: live own SQL Server matrix (#817)

Exact integrated sealed candidate:
`f17401c88307f842c4f98546b5b73f85409b4fec`, dirty=false, SHA-256
`3ebfa6012313dcb49dd4293c3aa207dd35a421e3bf3a534e044ecb310cf418c0`.
Public fixture gitlink `0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`.
The reviewed runner SHA-256 is
`add9eec383e634d2ea816aabf26e7d69dca1dac6ef44345fd251221c51d5a942`.
Native source invocations: zero. Every source create/import/apply/export
was via the exact sealed own candidate.

| Profile | Scope | Directed stages | Raw+XML family scores | Individual malformed-source refusals |
|---|---|---:|---:|---:|
| 8.3.27.2214 | original seven | 7/7 | 49/49 | 7/7 |
| 8.3.27.2214 | all twelve | 7/7 | 84/84 | 12/12 |
| 8.5.1.1529 | all twelve | 7/7 | 84/84 | 12/12 |

The twelve families are Catalog, Document, Report, DataProcessor,
Task, BusinessProcess, DocumentJournal, Enum, ExchangePlan,
ChartOfCharacteristicTypes, ChartOfAccounts, ChartOfCalculationTypes.
The generated File seed is 4,096,000 bytes for the original seven and
4,644,864 bytes for each twelve-family profile. These are compact public
fixture controls, not full application databases.

Every stage checks the complete canonical source and the individual
authored Form UUID's physical descriptor/body presence, unchanged
nonservice table definitions and rows, exact packed DBNames, empty
ConfigSave, unrelated service payloads and unchanged repeated apply.
Complete Form removal reproduces all three original cache payloads;
each individual malformed import refuses and leaves the full database
census unchanged. The own bodyless source import, which refused in the
previous integrated `3b7667df9` run, now passes for every family in both
profiles, retaining the descriptor and restoring the body successfully.
All three disposable SQL databases were dropped after exact F-volume
physical custody verification, and their absence was rechecked.

Immutable receipt SHA-256 values:

| Receipt | SHA-256 |
|---|---|
| Original seven aggregate | `9c9086ed4732ef7a87efe801e1c7fc10633aed6ccb36dc1ff51a0d2df293f8f4` |
| Original seven 27 case | `fdc8081a93c9421baa5b07c794ee5f293a3413db68ffd4e6bb2414b71ca787e4` |
| All twelve aggregate | `ff731adc3339ef72f98dcb953db050564dc99684e2f8de156aaf8b5fae542c18` |
| All twelve 27 case | `040927a6c3e66061b9bbb816708673cd37709c68145ca78c2d73d7c84ce23aca` |
| All twelve 1529 case | `61f4bda849f475c176ec090128469445ac74df36b9c90708fc96a5c35b04a650` |

The receipt hashes and every directed/negative score were independently
read back after completion. This is live platform-free SQL Server
roundtrip and preservation proof; it does not close unmeasured owner
roles, ordinary Form variants, or independent native equivalence.
