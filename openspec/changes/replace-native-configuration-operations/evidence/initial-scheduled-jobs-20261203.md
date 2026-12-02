# First ScheduledJob publication — #817

Base-configuration scheduled-job tables and initially predefined instances,
not incremental modification of existing runtime jobs or extension job
reconciliation. The complete descriptor is reconstructed through the closed
compiler inventory. Both profiles use the measured existing job table layout.
Job numbers follow reference attributes, sections and reserved catalog
coordinates, then the constants singleton name. Job-only configurations
start at 53 and reserve `Consts` immediately after the jobs. Only the registry
SI changes in otherwise identical native controls.

## Independent File controls

Ten controls were generated from the public clean-room XML corpus using native
8.3.27.2214 and 8.5.1.1529: ordinary, predefined, all nine Coverage job
descriptors (mixed with Catalog, Document and the existing controls), and two
standalone controls on each profile. The standalone predefined control also
uses a nonempty description and key, disabled `Use`, retry count 7 and
interval 25. All ten candidate plans match every native SI body (**160/160**),
complete DBSchema, DBNames, all created job table names and promotion.

All ten own File applications on new disposable copies match those results,
including ordinary empty tables and six populated predefined job relations.
The original stage backup hash and unchanged no-stage repeat are exact.
Row comparison preserves every cell other than the fresh instance identity
and the physical activation-container timestamps/padding. The activation
container has exactly one `$Stream$` element; its name, non-time header
fields and complete logical schedule payload match native. Native padding
contains unspecified bytes, so the candidate uses its own canonical V8 writer
and never copies those bytes. A fresh ID derives from publication generation
and metadata identity; a replan with the same generation reproduces it.

Independent native readback of both candidate and native-applied databases
for predefined and all-coverage on both platforms compared **196/196** XML
tree files including ConfigDumpInfo.xml (45 + 53 per profile): zero missing,
extra or changed files. Native readback is oracle-only; the candidate apply
process was launched with an empty PATH.

| Immutable artifact | SHA-256 |
| --- | --- |
| Mixed native manifest | `31b3e356460d405bf95a2395bc40e2021692b16353501a2c77c613f8285f2c45` |
| Standalone native manifest | `2915eda5dc741ed99f8e7aecfa6c481b5c6cd6fa8450166008d43642c0692cdb` |
| Mixed replay | `267f30821b320c39c0753c9894a47620ae24ae3e6beb481a149554617251ec5a` |
| Standalone replay | `9a5cf985bc4453acb2fd9aa5a199f4bc28db9b07076b41dcc200541f945694e3` |
| Mixed File apply report | `9da83108979f75fb968b0a4cbe861ceaf4a553e9b86a8b32fc0d5d984413c48c` |
| Standalone File apply report | `6e960e5413793a2e1cf6538c97e76e0f112b68867e6ff849897c646bdade3629` |
| Native export comparison | `a125ce9c47888e0b33c87139333f2764f02b2a17efd42dd44c57e4e2fe2e4c15` |
| Replay executable | `ff930f64a8cceef988be0ab41797a4cd4543414ff7e7057d96b9fe0935f3da7c` |
| Own File apply executable | `457f319badabe82af12444a54a5bafc913ce94fec9ad523d69f3b79d3b514477` |

## Live PostgreSQL and SQL Server

Standalone predefined controls with nonempty text and key were applied on
all four backend/profile combinations. Each verified rehearsal, first apply,
no-stage repeat, exact recovery, refusal to recover after a changed text
value including trailing whitespace, and refusal after a changed binary
parameter value. Recovery succeeded after restoring the exact original cells.
PostgreSQL's existing version-two recovery format binds the publication
generation and clock for both Node and publication-derived job identities;
the serialized field name remains compatible. MSSQL verifies text by exact
UTF-16LE binary and byte length, blobs by exact bytes and length, independent
of SQL collation. All disposable databases were verified dropped.

PostgreSQL used native-imported staged test fixtures. SQL Server used the
verified synthetic native File ConfigSave stage with converted headers and
exact readback, **not** an end-to-end native XML-import claim. The candidate
test executables ran with empty PATH and the own initializer. The only
native operations establish or read back the oracle, not candidate apply.

| Backend/profile | Manifest SHA-256 |
| --- | --- |
| PostgreSQL 27 | `e5dc8e367aa5a3a8342954f9fec933f82936440e1b20b947a1ed1cfe6309075b` |
| PostgreSQL 85 | `715fee5b942cfd4a5b2974d5afc3f3ce647d6372b216b26ef93491301ca39453` |
| MSSQL 27 | `f07a1e7c87a935a4db5bbb2de49cf3f2cc4d6c1af8ac78827597522f818775b0` |
| MSSQL 85 | `ee884b0c9f76fe580bdd158a28c09091b4a1e282819c363729e68baf4332f113` |

## Regression and remaining work

- Red commit `2f4a74b48e246c88e24a8b6481c8bc26a1784619`: all 12 parameterized
  job-only/mixed cases refused because ScheduledJob generation was absent.
- Two focused green tests verify exact native table allocation/cardinality,
  every typed seed cell, V8 activation framing and deterministic replan with
  a distinct fresh generation.
- The physical-adapter baseline adds exactly one new production file with zero
  guarded occurrences. Every existing fingerprint is retained unchanged.
- Four read-only full Coverage preflights (original/Russian, both platforms)
  now stop at FunctionalOption schema/service generation; all input DB hashes
  are unchanged. No full configuration apply or release acceptance claim is
  made. Other families, source ingestion parity, non-initial updates and
  runtime job changes remain subject to their own contracts.
