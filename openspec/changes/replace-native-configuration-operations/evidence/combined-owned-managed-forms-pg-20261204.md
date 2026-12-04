# Combined own-only managed Form lifecycle — live PostgreSQL (2026-12-04)

Seven retained owner families are exercised together in one compact
generated configuration per exact profile: Catalog, Document, Report,
DataProcessor, Task, BusinessProcess and DocumentJournal. The same stage
adds, edits, restores or removes the managed Forms of **every** family;
the harness refuses a coalesced state which does not contain the intended
edit for each family. This covers cross-family registry/cache ordering in
addition to the individual permanent File and SQL planner regressions.

Exact sealed executable: commit
`7ea91b8f35b51a9f3b2d4fb00df238a8d7f45669`, `dirty=false`, package 0.9.0,
SHA256 `c5229c0eaaea1408ae343a2f0c8c6dd5494af0893fb695f681fc9531d0b1fa6b`.
Generated fixtures are pinned to public submodule commit
`bb31bffce5a7c9f1cf3f296b529f96ebf640c6bf`; the actual consumed source hashes
and the complete authored/canonical tree hashes are recorded separately in
the immutable per-profile manifests. Both File seeds are exactly 4,096,000
bytes (3.90625 MiB), not a large typical application database.

Runner `tools/own-generated-managed-form-sql.py`, executed SHA256
`bce1d946dfdb605a58c51a7299c6b577f8c2aa4054f1934f6dbb55dfcb849524`.
The runner verifies sealed build-info and the public fixture gitlink,
hash-binds the reviewed native-disabled custody helper, uses only the own
executable for source I/O, is dry-run by default and needs explicit owned
disposable target confirmation for execution. No native source executable
was selected; `native_invocations=0`.

| Exact profile | Valid states | Family source scores | Individual malformed-source refusals | Receipt SHA256 |
| --- | ---: | ---: | ---: | --- |
| 8.3.27.2214 | 7/7 | 49/49 | 7/7 | `754636db0a13463b6828dbd5925dc66b7a718fb48f31f579bf57b219eda420ab` |
| 8.5.1.1529 | 7/7 | 49/49 | 7/7 | `7af679c0b1e399944db916e0ced32a3327012a7624ea3e2546a30b35b7a97387` |
| Total | 14/14 | 98/98 | 14/14 | aggregate below |

Aggregate terminal manifest SHA256:
`61c049e6a313cc70b6aa52a15d5b373fbee0be1703d3a2b7eea62a19c0c892ce`.

The baseline of each disposable PostgreSQL database is initialized and
imported/applied by the own tool from its own canonical File export. Its
complete SQL source export matches that canonical File tree apart from
derived ConfigDumpInfo. The seven directed states subsequently add all
Forms, edit their bodies, edit descriptor flags/presentation and applicable
owner refs, restore, remove their bodies, restore the bodies and remove the
members. Task/BusinessProcess/Journal retain their measured unreferenced
owner contract; Catalog/Document and Report/DataProcessor include actual
owner-role transitions. The 8.5 Journal includes the pinned public
navigation/dynamic-list Form. Every family's declaring owner, Form
descriptor and body hash/presence matches the authored state, and the
complete exported tree matches as well. All seven stages clear ConfigSave;
each repeats as an exact physical no-op.

Every existing import changes only ConfigSave. Application relation
columns/index definitions/rows, packed DBNames and nonselected `.si`
payloads are unchanged. The selected Registry/HelpProps/Synonyms payloads
return exactly to their baseline after inverse. After the settled inverse,
each family gets its own malformed managed Form source import; all fourteen
fail before changing any captured database row or catalog. Whole physical
snapshots and every per-stage payload difference remain in the local
immutable receipts. Both newly owned SQL databases were dropped only after
verifying their exact cluster/name custody and zero clients; absence was
confirmed. The active database default tablespace and data/WAL/temp storage
were independently checked to be on the adequate owned laboratory volume
without redirection; no database storage was placed on the critically full
other volume.

This is a genuine own-only cross-backend source and physical preservation
roundtrip, not an independent native SQL parity claim. MSSQL on the current
integrated candidate and the other Form owner families/reference contracts
remain separate acceptance areas.
