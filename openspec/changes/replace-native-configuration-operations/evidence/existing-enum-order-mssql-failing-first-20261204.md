# Existing Enum order: SQL Server failing-first control (#817)

The same small generated source and verified custody helper are exercised by
`tools/own-enum-order-mssql.py`. The candidate from the successful PostgreSQL
increment (`15b9567e32bae024d0494286b417bd507d3e9f86`) creates a disposable
SQL Server base, imports/applies the initial three-value enumeration and
exports the canonical source successfully on 8.3.27.2214. Reordered source
import changes only the pending stage. The valid ordinary apply then fails:

```
Enum.CovTemplate: ChildObjects/EnumValue: reordered
S1: data-change: Enum.CovTemplate: ChildObjects/EnumValue: reordered
```

The whole physical catalog and every table row are unchanged. The created
database was dropped, absence confirmed; 1,818,435 bytes of temporary files
were removed by the verified per-case cleanup. No registered runtime session,
native configuration tool or external configuration was used.

Binary SHA-256 `20a9e09af543271e9f7c6bfd7b8ec420502d0494bf667cded3ce4c6c18f85a10`;
runner SHA-256 `038db1f886d35478348e8a6244ac7a59ed58d600f7ef34efb05a5cdd5a886cab`;
receipt SHA-256 `ba4eeca58f5ebcb2d9d27a5189995935e332e6132b2edd2b35404486e5286dac`;
index SHA-256 `44be27dd436b24da427979466a015d577cb58a03236dc82a7b948e070c1366c8`.

This is the reproducible red control for the next SQL Server executor
increment, not completion of the shared requirement. The test also defines
round-trip source/order, catalog, unrelated-data, cache, stale preimage,
repeat and inverse checks to run after the fix. Exact guarded recovery and
both build-profile live acceptance remain outstanding.
