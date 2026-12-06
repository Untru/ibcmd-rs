# Real PostgreSQL query admission — measured failing-first checkpoint

The sealed clean candidate `fc6b93b1a7c465531efb8bed60f0c0a363b97f29`
(SHA256 `4cf17c605c68d2fbae120ada61149cc2e6368e035e1b7532be7eeb8570ce8b37`)
was compared with native 8.3.27.2214 and 8.5.1.1529 on separately restored
compact, generated mixed-physical EDS fixtures. This is a **RED** checkpoint,
not PostgreSQL query completion.

The independent native `export info` output supplied the status reference.
Both implementations were asked for the unchanged status, a version changed
in that reference, short changed status, a shallow Catalog, recursive EDS,
recursive Configuration and two unknown-object refusals (absent destination
and existing sentinel). Each candidate command ran with `PATH` empty and
platform discovery variables removed, both with explicit and implicit profile.
The empty case used native `reset` on a separately restored initial stage;
both Config and ConfigSave were verified empty before the reads. Queries were
compared by exit code and exact output file bytes, including BOM, with stderr
and stdout digests also retained.

| Profile | State | Matched query invocations | Complete raw data and catalog unchanged (native / own) |
| --- | --- | ---: | --- |
| 8.3.27.2214 | prepared | 6/18 | yes / yes |
| 8.3.27.2214 | applied | 6/18 | yes / yes |
| 8.3.27.2214 | empty | 8/8 | yes / yes |
| 8.5.1.1529 | prepared | 6/18 | yes / yes |
| 8.5.1.1529 | applied | 6/18 | yes / yes |
| 8.5.1.1529 | empty | 7/8 | yes / yes |

The real EDS-bearing databases expose two related gaps on both builds:

- Info/status refuse a valid graph: five inline children have no canonical
  metadata roles (ExternalDataSource Function, Table Field, Cube Resource and
  Dimension, DimensionTable Field). The native command produces the inventory.
- Recursive selection exits successfully but emits only the EDS root, not the
  native Cube, Table and DimensionTable sidecar XML. Recursive Configuration
  likewise omits these files. Shallow Catalog and both unknown-object cases
  already match.

On a genuinely empty 8.5 database, explicit profile produces identical 2.21
inventory bytes; implicit profile produces 2.20. The empty 27 implicit
case matches. Establish the dialect from measured physical data, if possible;
do not claim an implicit-profile match without evidence.

Every one of the six independent owned databases was dropped after full
raw row, relation identity, column, index, DBSchema and SchemaStorage checks.
The original native archives were hashed before each restore and left intact.

Local compact run: `own-pg-query-replay-7d50caee12`, `run-index.json` SHA256
`2e6c2b7c059c1df84020b1ab6608ce0dbcadc5d78fbcbc5a0102d1294a8922bb`.
Harness `replay-native-pg-export-queries-20261203.py` SHA256
`ad9c3a3434f21bd302b8cf56a191bd30c6d93ad7494c0aad2dc0665baa000d53`.
The candidate-to-native comparison is intentionally kept red until the
recursive graph, inventory and explicit/implicit dialect differences are
resolved and measured again.
