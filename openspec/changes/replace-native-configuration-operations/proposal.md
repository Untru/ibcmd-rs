# Replace native configuration operations

## Why

Issue #817 requires the complete File, PostgreSQL and MSSQL configuration
cycle to work when the platform's `ibcmd` is absent. Staging `ConfigSave`
and exporting its completed overlay do not prove that the database schema
or its service information has been applied.

The current File and PostgreSQL command routers refuse apply. MSSQL has
an own apply for measured classes, but still refuses other structural and
recovery states; extension routes also require the external `rac` program.

## What changes

- Record the command/backend and process-dependency audit, including commands
  that are refused rather than secretly delegated.
- Start with an atomic multi-table publication primitive in `ibcmd-filedb`:
  one locked descriptor, one work copy, complete verification, one publication
  and one pre-operation backup for all selected CONFIG-family tables.
- Retain the single-table API on the same publication path.
- Replace normal CF database-load resource quotas with checked Source
  accounting, and convert complete measured archive versions maps before
  staging across all three database backends (#877).
- Keep the complete backend-independent apply plan, File/PG executors and
  remaining MSSQL classes as open acceptance work. This first increment does
  not enable `config apply` for File or PostgreSQL.
- Extend the measured main-configuration export-query contract to
  PostgreSQL using its protected row reader, shared inventory and
  selected-object writer rather than a separate backend format.
- Preserve release boundaries, baselines and all mandatory checks. A refusal
  remains a refusal, not a completed independence requirement.

### Reimport of the complete active ordinary configuration (#817)

A direct export followed by a full XML import may retain the active
generation. The File and PostgreSQL publishers need to distinguish an
identical, complete preparation from a collision that changes storage.

Also classify the three-row SQL Server service refresh observed on
8.5.1.1529 separately from a full same-generation reimport.
