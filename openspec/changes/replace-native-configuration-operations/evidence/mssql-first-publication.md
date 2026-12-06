# Own SQL Server first publication — #817

Historical evidence from the earlier #817 prototype, retained for provenance.
The current #872 executor deliberately does not reuse the executable inverse
described below: row equality and an empty table do not prove exact physical
ownership. It retains changed preimages and binds catalog checks instead.

The v0.7.0 baseline failed on the own-created seven-row stage with
`Config holds no versions row`. The new initial route uses the shared
portable plan, retaining an explicitly empty active configuration. It
does not enter the existing-change gate with an invented old generation.

The executor verifies the storage profile, binds all six row/schema
preimages, and takes exclusive transactional locks. It checks year-offset
and extension-state dependencies, renders physical tables and indexes
from the shared typed schema, promotes staged payloads, publishes service
rows and schema, and verifies the complete planned output before commit.
Existing-change planning and recovery retain their original route.

The historical first-publication artifact contained checked `restore.sql` plus a
manifest when bytes are retained. It restores the exact pre-apply stage,
Config, Params, Files and schema; checks the published postimage; and
refuses to drop a newly created table containing application records.
It refuses an existing artifact directory. Manifest-only mode retains no
restore SQL containing preimage bytes.

## Measured candidate runs

The candidate ran with empty PATH and all native-discovery environment
variables removed. No native executable implemented a candidate operation.
The historical candidate binary SHA-256 was
`271b019a5a3555eb5d3db26296d40861a615ffdddd77b3b81fdd119337d36262`;
it was built from the integrated bootstrap plus this first executor before
the new unit tests were added. These receipts are implementation evidence,
not the final committed-head release acceptance.

Immutable private receipt `mssql-first-owned-87cc2bff.json` covers four
disposable databases: both 8.3.27.2214 and 8.5.1.1150, each with the tiny
source and a two-catalog/document source. Each passed own create, import,
apply, export, repeat and exact full-database recovery. The active and
staged export trees were byte-identical, repeat changed no table rows or
columns, and recovery returned all 72/75 tables to their original contents.
All four databases were dropped after checking their physical lab paths.

Receipt `mssql-first-negative-ed1273e6.json` separately covers both profiles
with an unrelated populated control table. Dry-run and rehearsal left the
entire database unchanged. An injected failure after publication writes
rolled all changes back; attribute drift rejected the saved plan without
altering the drifted preimage. Recovery refused to drop a new catalog table
while it contained a probe record and preserved that record. Removing only
that owned probe allowed exact restoration of the full original database,
including the unrelated control data. Both disposable databases were dropped.

## Local verification

```text
cargo test --locked -p ibcmd-config-apply
cargo clippy --locked -p ibcmd-config-apply --all-targets -- -D warnings
```

The crate's 217 unit tests, six File snapshot cases, three portable first
publication cases and eleven shared snapshot cases passed. The separately
configured live PostgreSQL test remains ignored by the offline command;
it is not included as a live backend success here. The two new SQL first
unit cases cover source drift, rehearsal postconditions and recovery
artifact completeness/non-overwrite behavior. The new first-executor
policy entry is empty; shared format rules are recorded separately in
[the reviewed bootstrap inventory](bootstrap-policy-inventory.md).

The broader #817 goal remains open: other initial families, existing-state
transitions, File/PostgreSQL integration and complete no-platform corpus
acceptance are required before claiming a complete cycle.
