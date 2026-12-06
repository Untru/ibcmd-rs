# Initial exchange plan publication — #817

Scope: first publication of the measured ordinary `ExchangePlan` descriptors,
including independently generated current nodes, attributes and sections,
ordinary common attributes, Catalog/Document registration content and shared
change-registration tables, and distributed plans. This is **not** completion
of all ExchangePlan layouts or of #817. The candidate planner and executor do
not invoke any native program; native programs are used only to establish
test fixtures or to independently read back results.

## Independent native controls

Synthetic configurations on native 8.3.27.2214 and 8.5.1.1529: 6 basic,
6 additional and 10 edge controls. The candidate admitted 21 of 22 and
reproduced 336/336 service-information rows, the complete schema and name
allocation, and the promotion rows. Fresh mobile generation and operation
timestamp are compared as independently generated values, not copied from the
oracle. The current-node identity is derived from the fresh publication
identity and the declared ThisNode identity; the two identities are distinct.

The remaining control (8.5 zero-description) had a native `versions` count of
40 for 41 entries, including the generation. It was refused before writing;
the staged database SHA-256 was unchanged. The native readback experiment in
`versions-count-native-readback.md` disproves accepting this count as an
alternate dialect. Native XML ingestion also refused the `AutoRecord=Auto`
control before apply. Neither case is counted as successful parity.

21 real candidate File applications matched the expected schema, names,
16 SI rows per control, and typed seeded row values; repeat application with
no stage left the file byte-identical and retained the preimage backup. An
independent native export of four of these outputs compared 190/190 files
byte-for-byte, including `ConfigDumpInfo.xml`, against native originals.

| Immutable artifact | SHA-256 |
| --- | --- |
| Basic native manifest | `7834aa41703091fda37a831d81497aff44e202b651cd81e5eccd21dd9182f5e8` |
| Additional native manifest | `0d70da5228a1bb2b2bff5da87ac975eff3a63c9b6f47b9d1bfef6f9ea3e42194` |
| Edge native summary | `0a4d131bab2944fd2b6cb762b45862ff70eefcb977b6e3966b36933cc3c2e21f` |
| Basic replay report | `a52587c1f2cfd74a91ffa383124b63d9ebfa02c2a3b5a303b4eae6146762933c` |
| Additional replay report | `5b016cf75975180d460228300bc846f9a0790ced0071f433657198d8155fd065` |
| Basic File apply report | `a43ed713feef541067d3019f71e28859b2182ccb78e50a804042583409641347` |
| Additional File apply report | `733fc6ed51235af4cbf6c800a03b6b3a26f061f35555fef0f75c367547968c9f` |
| Malformed File stage refusal | `436f7a80e083b0ee1f9eb6151c3ff0b94d50d177e23b9ba2b9b07e86586e4a3e` |
| Independent File export comparison | `2397a9fc4d2d532f03c2f9a6afbf649ce5e704a00af89a007a2144b5346f8746` |

## Live SQL application and recovery

On each backend/profile combination the `owned-fields`, `more-defaults`
and `multiple-content` configurations passed first publication, no-stage
repeat, recovery rehearsal, refusal after a seed postimage change, and
verified terminal cleanup. PostgreSQL recovery records bind generation and
typed clock to the exact postimage. MSSQL captures the actual server-assigned
rowversion in the same precommit SQL session; a no-op UPDATE is detected.
No candidate execution process uses native ibcmd, including during recovery.

PostgreSQL used native-imported test stages. MSSQL native import refused the
owned-fields source on the disposable initializer; MSSQL apply therefore used
an independently verified synthetic native File `ConfigSave` stage with
converted backend headers and readback. This verifies apply/recovery, **not**
MSSQL end-to-end XML import parity.

| Backend/profile | Owned-fields manifest SHA-256 | More-defaults manifest SHA-256 | Multiple-content manifest SHA-256 |
| --- | --- | --- | --- |
| PostgreSQL 27 | `56ae46eebc45b4099505a2d395116a5c24b57416dce60ca6602afcb115f24a4e` | `f55dcd0699890edeff14c54419ac361b343a9350a78f68f4446c23d5f94230ca` | `f4254f7c0462d62826fe26bcb3b56142de888e9286239f0cf25fc695a72d6114` |
| PostgreSQL 85 | `5c8e03d203243f13966ce80aca8e3be0d5434202cafe07dda06fc7fb71a487e1` | `6e56d023e66c0c907c4a6ed9a5b8d0b4f1a256411e8f2fbe2661317df79e44ac` | `5badc814b55a0b73934e22d94c2f6e2472032f8b1d57a17ec972a2315106ed96` |
| MSSQL 27 | `f8b187920835b6b3f32bef6289fadbc0885bf6823b79215717f3e47002081a3a` | `39cbc7c596c7d087ba501b59b4746c26b59b435eeef8c022508c1d3bb9856b83` | `547aad1ee58c51c5b4ff21a8719a01e6a78cd19ade25db7bb1e1dfc9d99eebd7` |
| MSSQL 85 | `55a45314b1fbaca1774ad40513dea046a60ac15422b2e2135518eb5cbaca2fc8` | `c9e79b80b887a004dd1f280eefb528cf563e5b39b2f7211c5710ca192ba5aeea` | `25828f6b07be17d2c2a835d602a3036a7815f1f4f1304788100b7e747a5dbf35` |

## Targeted regression contracts

- Engine `bootstrap::exchange_plans`: exact typed defaults, node relations,
  shared indexes, change-registration identities, content drift refusal.
  The first node-relation contract was committed red before implementation.
- SQL integration `postgres_first_live` and `mssql_seed_recovery_live`:
  seed parameter/rowversion sealing, repeat, recovery and drift refusal.
- Physical-adapter policy: one new file inventory with **zero** guarded
  occurrences. The only two changed existing fingerprints are the same
  `entry.tag == "R"` and `entry.reference.starts_with("Document")` predicates;
  the enclosing condition now uses the caller's `document_owner` flag instead
  of `kind == Kind::Document`. Their occurrence counts remain one. Old hashes
  `e1a878d6e9cecfbe7c5298b522020bc18352093cf35211cf48fe5d2d5d36d32d` and
  `e2b84ace277716e4d365b97ad4606f7351438c8d31051f4316a05c06317c88c4`
  are not new compatibility policies; see the exact baseline diff for the
  two replaced hashes. Other baseline records are retained unchanged.

### Independent review corrections

The independent review of `4226a38d7e746f3471d91e2e2d9151634d401811`
found four admission gaps; sealed review SHA-256
`45b55527891fb4b15c3aaaf474498a4d378bc1c2ba13e0333c6174c76aff0122`.
Regression cases first failed on the reviewed revision: eight generated
identity/XDTO cases were admitted, an indexed unlimited section column
was admitted, and six inconsistent counted-collection/BasedOn cases were
admitted. The fixes validate all generated pairs from the schema-owned name
reader (both owner and section), identity disjointness and reserved type
sets, XDTO type/property NCNames, all direct and nested member collection
cardinalities, and the exact empty BasedOn wire shape. Explicitly indexed
section fields now use the same physical-key guard as ordinary attributes.
All seven ExchangePlan regression tests passed after these corrections.

Read-only replay rebuilt after the corrections (executable SHA-256
`abe0ac0978bee1d22b9065e573da536076b36ae07b5d1e712915db8f4ff5e5d5`):
all 21 admitted controls still produce the same exact replay reports;
the single malformed native counter is still refused with the same report
SHA-256 `507d5772eb67ec68904c27e4ba9aca587826a39279757b11c466fc863a99a3`.
The basic and additional replay SHA-256 values above are unchanged.

## Still open

The four complete Coverage preflights (original/Russian profiles on both
platforms) now stop before publication at the unimplemented ScheduledJob
schema/service generation. They are not successful full applications. Owned
forms, help and templates of exchange plans, registration of unimplemented
owner families, separation, history, extensions and non-initial structural
changes require additional contracts. Full Coverage/BSP/ERP acceptance across
File/PostgreSQL/MSSQL, source compiler and CF/EDT routes, repeat/dynamic apply,
and recovery remain release-blocking.
