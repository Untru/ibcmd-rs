# Direct import admission and publication

The standard XML import keeps one SQL handle with the requested certificate
policy. A plain engine probe precedes engine-specific preparation. Older or
unknown versions refuse before target or temporary database writes.
Standard import admits only the built-in TDS client. External sqlcmd/bcp helpers
cannot establish the mandatory encryption and certificate contract and therefore
refuse locally before process launch or any database request, even when certificate
trust is explicitly requested. Their other research consumers are unchanged.

Before mode selection and any target-dependent compilation, take a short locked
snapshot of complete Config and ConfigSave rows and the dynamic Params records.
The snapshot retains the database GUID, row counts and SHA-256 of a canonical
multiset of complete row headers and full BinaryData digests. SQL Server 2019
supports SHA2_256 on varbinary(max); no prefix or byte truncation is permitted.
The same expression runs under publication locks before changing ConfigSave.
Other Params licensing records are independent of configuration preparation.

Publication also compares every prepared part against the loaded staging table,
including its file name, part number, kind, total size and full payload digest.
It refuses missing, extra, duplicate, changed or truncated parts. Checks and the
existing replacement execute in one outer transaction with explicit rollback on
error. The generated replacement's inner COMMIT cannot publish before the final
ConfigSave payload check. SQL text is never searched for transaction keywords.
The existing unfinished-LIVE lock/guard remains outside the publication lock order.

Research-only per-row and offline script generation retain their existing route;
the standard import uses the guarded bulk route. No transport default is weakened.

The snapshot reads/hashes all configuration storage, adding bounded-by-input work
to preparation and publication. This is deliberate integrity work; actual SQL 2019
timings must state that cost separately from native apply and the full cycle.
