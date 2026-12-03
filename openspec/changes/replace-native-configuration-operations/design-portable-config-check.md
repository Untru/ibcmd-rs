# Native-free metadata check — #817

## Observed contract

The compact native File controls on 8.3.27.2214 and 8.5.1.1529 show that
`config check` succeeds for an empty database, a completed stage and an applied
configuration without changing even the physical data file. A malformed BSL
module imported successfully and was not rejected by check: this command is
about metadata, not syntax checking. Removing the declared CommonModule
descriptor from Config or ConfigSave produces exit -1 and the metadata integrity
diagnostic on both builds, also without modifying the data file.

For a complete preparation, both builds reject a malformed `deleted` count,
unknown flags and a removal of a row still present in the effective configuration.
They accept flags 0 and 1 naming an already absent row, duplicate absent names,
and the measured inline metadata identities (not independent physical rows).
An orphan historical alias, a valid history without matching aliases and
historical names in a complete preparation are outside the selected metadata
graph; both builds ignore them. A malformed active history is an error.

## Design

Read both main configuration tables under the File read lock, a PostgreSQL
read-only transaction, or a dedicated MSSQL transaction with held shared table
locks. Validate physical part ordering, total sizes and case-insensitive name
identity before resolving the active generation and completed preparation with
the existing storage view. A stage that cannot be established as complete is
not evidence of integrity. Validate the effective versions inventory and the
declared Configuration root and descriptors on these immutable bytes; reuse
the existing typed root-metadata extraction checks without materializing an
export. Do not run BSL compilation, update database schema, apply the stage or
repair anything in this read operation. `--force` does not permit bypassing
any check or taking over a different target.

Use the schema-owned root service reader: the legitimate native unsigned root
ends with an empty signature field, unlike an ordinary descriptor row. Parse
the full descriptor rows strictly, including owned-group counts, and the actual
version services. Historical aliases and the preparation's deletion list are
classified before creating the immutable view, so the graph and the sink read
exactly the same rows. SQL Server must expose the database metadata and security
policy census before accepting an empty result; PostgreSQL uses the locked
ordinary non-RLS relations in its read-only snapshot.

Native `repair` on the settled controls is a no-op, including completed stages.
That observation is not sufficient to implement repair of interrupted stages.
The separate repair operation must measure the real interrupted states and their
commit/rollback/fix-metadata behavior before performing any writes.
