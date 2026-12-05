# MSSQL incremental XML staging collation (2026-12-03)

On exact 8.5.1.1529, an own-created `en_US` disposable SQL infobase
successfully completed its first XML import and apply. A second actual XML
import with a changed root Comment refused before ConfigSave replacement:
SQL Server error 468, conflicting `Cyrillic_General_CI_AS` and
`Latin1_General_CI_AS` at the prepared-stage name join. The prior
candidate was `8708e0ef3b214d339e9bd6a2c9d0b10abfa9ca3f` (the
complete native-free lifecycle and its separate ru_RU control are recorded
in [the exact profile evidence](initial-mssql-851529-20261203.md)).

[Native creation trace](../../../../docs/apply/native-infobase-create.md)
sections 3–4 establishes that both Config and ConfigSave FileName columns
inherit the target infobase's collation. Native locale `en_US` changes
them to Latin1_General_CI_AS; `ru_RU` uses Cyrillic_General_CI_AS. The
tempdb stage table is independent of that locale. The staged row's
name comparison must therefore be aligned to the target database's
native collation, not to a guessed global/binary collation. Before any
ConfigSave replacement the new SQL body requires both actual storage
columns to have the target database collation; only tempdb name
grouping and its two equality comparisons explicitly adopt
`DATABASE_DEFAULT`. The existing complete prepared-part byte proofs,
row-count and preimage publication checks remain unchanged.

Permanent portable generator regression first failed at the verified
collation guard (RED log SHA-256
`d12b3b6f47567fb4bd213fffa70761c305502bef317efc0237ef536eb0c82f74`).
The 45 ibcmd-sql portable unit tests pass (GREEN log SHA-256
`d9dba0c80abad8210e49768a68f1827ebc1da348122b617c513bce0b0ed130d5`).

The opt-in SQL-only test executes the actual extracted bulk apply body
against two newly created disposable SQL databases with the exact
native locale/collation mappings above. SQL observations confirmed
Latin1_General_CI_AS target / Cyrillic_General_CI_AS tempdb on `en_US`,
and matching Cyrillic collations on `ru_RU`. In both, case-insensitive
native name lookup preserves the stored Config Attributes while the
staged FileName and payload retain exactly their supplied bytes. An
independent deliberate target-column collation mismatch refuses before
mutation; the complete prior SQL snapshot digest is unchanged. Both
disposable databases and owned tempdb stage tables were cleaned up.
Live test binary SHA-256
`4eca8e58e6e3027ca9ecfd39967ac3c2d95e9d96f48caafa88414a4f4a69c36b`,
live log SHA-256
`ec2eb254e6ba5c287fc5f940390542facb15e9572ff9e5a2690bdf5fb15a940f`.

This is a focused live proof of the SQL generator and guard; a fresh
integrated candidate CLI build must additionally replay the full
en_US XML staging route. This fix does not confer any new apply
capability on an existing 8.5.1.1529 configuration.
