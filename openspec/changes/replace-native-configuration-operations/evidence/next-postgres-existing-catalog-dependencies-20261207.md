# Next existing Catalog PostgreSQL consumer — dependency audit

The File-only additive Catalog increment reuses the shared S1 typed plan
and exact build allocation. It must not enable PostgreSQL by removing the
explicit unconsumed-plan refusal. The protected current master PostgreSQL
first and body-only paths and #884 interrupted-first repair remain intact.

Historical retained dependencies in the #821 history:

| Commit | Required ownership |
|---|---|
| `63d6497e9` | Empty structural generations; typed table/index projection (`empty.rs`, `shape.rs`) and exact bound persistent catalog/recovery handling. Not a populated executor. |
| `bc465fe72` | Persistent PostgreSQL type identity preconditions. |
| `e8fc71ead` / `be8664788` | Bound catalog mutations and independently witnessed recovery. |
| `9d4f7c41d` | Actual populated copy, layout, index types, retained namespace, exact rows/MVCC identity, finalization and inverse (`postgres_apply/populated/`), with 32 files and 3,658 additions. |
| `d853917d4` | Final full SI epoch already incorporated in the shared File increment. |
| `9389235ca` | Exact 2214 and 1529 File/PostgreSQL Catalog DBNames allocation witnesses; distinct append/reusable policy is already bound in the shared File increment. |

`design-postgres-populated.md` and `postgres-populated-publication.md` at
`9d4f7c41d` preserve the positive ordinary string cases: both old platform
profiles, populated add/widen, repeat, verified recovery and explicit
finalization. Native measurements require a new table generation, the
measured row-version default, and preservation of other ordinary values.
Original identity/MVCC cannot be recreated from value equality, so retained
source generation custody is a prerequisite for inverse, not a replaceable
approximation. The historical follow-up fixes of physical/custody admission
require independent semantic review when recovering this chain.

Use these small retained witnesses on independently owned disposable SQL
targets only, exact `8.3.27.2214` and `8.5.1.1529`, with the candidate alone.
Coordinate merge conflicts around `postgres_apply/{context,physical,catalog,
recovery,repair}` and `snapshot/postgres` rather than overwriting the newer
receipt and first-repair checks. Reuse the current held connection and typed
plan; do not execute rendered MSSQL or invent authorization, namespace or
MVCC state. Recover the coherent populated transaction/ownership/recovery
seam as a separate reviewed #817 increment, verify actual populated default,
preserved cells and indexes, stale/late refusal, repeat and cleanup. Do not
claim live acceptance from merely restoring historical source.
