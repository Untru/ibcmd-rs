# Local extension registry inventory (#890)

## Contract

The measured native `config extension list` and `info --name=...` report
the active registry, including an entry whose prepared CAS is not yet
applied. Its hash is the active CAS root, not a digest of staged source.
The named query selects the exact registry spelling; this is distinct from
the historically measured case-insensitive extension export selection.
The output is produced only after a complete, valid active census. An
unknown name returns the measured diagnostic without partial stdout.

The registry envelope's leading A1/A2 tag is unsafe-action protection,
not the platform version. Decode the counted UTF-8/UTF-16 security profile
and following metadata/value fields using schema-owned layout constants.
Existing mutation and export admissions remain narrow, and broadened
read-only recognition does not authorize registry or security changes.

## Physical reads

File: retain typed order, purpose, scope and distributed-use flag from the
same measured registry reader; preserve existing non-inventory admission,
hold one read descriptor and refuse live next-generation registry.

PostgreSQL and MSSQL: establish ordinary relations, exact catalog layout
and metadata visibility before reading data. Bind their identities under a
held read transaction, validate the next-generation census and active
physical count and the measured field widths. Do not allow a view, RLS,
unclassified relation or a failed transaction to return a valid inventory.
No update statements, external process, CAS content or application data.

Reuse historical measured contracts (745ba5a20, 1339be6b8, 0ebf78d52),
the current held reader and schema constants; preserve current write
admissions. Test compact read-only File fixtures and synthetic SQL receipts.
Real SQL acceptance for the current tree remains a separate requirement.
