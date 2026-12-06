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
- Keep the complete backend-independent apply plan, File/PG executors and
  remaining MSSQL classes as open acceptance work. This first increment does
  not enable `config apply` for File or PostgreSQL.
- Extend the measured native main-configuration export query contract to
  PostgreSQL, reusing the ordinary PostgreSQL row reader, inventory writer and
  stored-object selector rather than introducing a backend-specific format.
- Add local read-only `config extension list` and `info --name` using the
  existing extension registry model and protected File/SQL snapshots. These
  commands report the active registry, not the prepared extension XML.
- Add guarded local `config extension update` for the measured active
  registry property transitions, keeping its CAS graph and unrelated rows
  intact. SQL live acceptance and unclassified generation modes remain open.
- Preserve release boundaries, baselines and all mandatory checks. A refusal
  remains a refusal, not a completed independence requirement.
