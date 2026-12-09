# Restore a retained enumeration permutation on SQL Server

Extend the measured forward publication on 8.3.27.2214 and 8.5.1.1529 with a sealed recovery artifact. Keep the existing before and after configuration fingerprints and record the affected typed ordinal rows, the database and relation identities, and the inputs required to reconstruct the same publication. Store only the original stage and the overwritten configuration and service rows.

For a committed Enum permutation, the built-in SQL Server client holds the transaction while the executor verifies the complete configuration and ordinal postimage and durably writes its seal. The executor records commit confirmation only after the client confirms the commit on that session. An incomplete receipt or an unknown commit outcome leaves the artifact unavailable for recovery.

The `mssql-config-recover` command reads the committed typed artifact. It derives the scope again from the old staged configuration and the published schema. The recovery transaction binds the database, the generated Enum table, the complete configuration postimage and the exact current reference and ordinal pairs. It uses those inputs to generate the reverse updates and restores the original ConfigSave stage and the overwritten Config, Params and Files rows. The transaction verifies the entire original configuration and affected relation before commit.

The ordinary interrupted-operation repair contract remains available through `infobase config repair`. The initial recovery scope covers a retained permutation of one ordinary enumeration.

Recovery opens artifact members through one held directory and refuses linked
paths or non-regular members. The three JSON headers each have a 2 MiB limit.
The preimage payload's byte count and SHA-256 are part of the commit seal.
Recovery checks the payload extent and streams its digest before decoding,
then rechecks the digest on the same descriptor after decoding. The payload
uses the extent emitted for that publication.

Both platforms sync the artifact files. Unix also syncs the artifact directory
and its ancestors after writing each commit record. The portable recovery
contract covers normal processes and transactions.
