# Initial configuration state and SQL Server preimages

Issue: #817. This increment supplies shared physical inputs and exact
transactional preconditions. It does **not** enable first apply or complete
File/PostgreSQL apply: their schema/service planners and executors still
need to be connected and verified end to end.

## Separate synthetic first-apply oracle

Two disposable SQL Server databases were initialized and imported by the
published `v0.7.0` binary (`babf7c6a`, SHA-256
`114dba8651455e1ae69f15276b66fd6922c6a8cc3d206812adaef6b181469ed5`).
Candidate processes had an empty PATH and no native discovery variables.
The 8.5 input is `tests/fixtures/file-infobase/tiny-source`; the 8.3 input
uses the repository's synthetic XML 2.20 empty configuration with the same
small common-module example and compatibility 8.3.27. Both imports passed
normal verification. Neither input is a typical/private configuration.

Native `config apply --dynamic=disable --force` was then run **only as a
separate oracle**, on platforms **8.3.27.2214** and **8.5.1.1150**. First
apply and repeat exited zero on both. Full before/after/repeat snapshots
were retained privately. The physical databases, whose data and log files
were both checked to reside in their disposable run directory, were dropped.

For these inputs the table count stays 72; no application table is needed.
Config becomes populated and ConfigSave is emptied. First apply also creates
16 `.si` rows and `siVersions`, creates `Files.MobileVersions.dat`, and
initializes `_DbCopiesInfoBaseUse`; it changes initialization service data.
The 15 non-registry `.si` payloads inflate to identical bytes on the two
profiles; the object registry varies with the actual configuration/language
identities and names. Platform licensing `.ui` records are opaque and were
neither copied into fixtures nor treated as a bootstrap template.

This confirms that promoting staged configuration rows alone is insufficient.
It does not prove a general cache generator or functional application startup.

## Physical snapshot and admission

`snapshot::ConfigurationSnapshot` retains every physical part and binds
name, part, creation/modification representation, attributes, declared size
and payload. File, SQL Server and PostgreSQL timestamps have different tags.
Its SHA-256 identity is independent of query row order, with length framing
and schema-generation data included. Missing parts, duplicate keys and
inconsistent lengths are rejected.

`validate` distinguishes `Uninitialized` from `Applied(VersionsRow)`.
It refuses nonempty Config without versions, invalid/reused generations,
dynamic history on an empty Config, missing first-stage service/root rows,
and unsettled or inconsistent schemas. It does not manufacture an active
generation and does not authorize bootstrap publication on its own.

## Real SQL Server guard verification

The actual in-process SQL client read a fresh seven-row first stage. The
generated guard succeeded under transaction locks, then rejected nine
independently injected changes: attributes, creation, modification, key
case, a trailing space in a key, payload, row removal, schema status and
published schema bytes. Raw UTF-16 name digests prevent SQL's string-padding
comparison rules from hiding a trailing-space change.
Every negative case rolled back. A call outside a transaction was refused.
Complete 72-table snapshots before and after all probes compared equal.

No native executable was used for these guard tests. The private standalone
probe binary SHA-256 was
`818ab8989e60f8afe7f25b4a3d481a40387cec8db557605138f4d2fbd452492e`.
Its manifest also binds the exact snapshot source files. This measures the
reader/guard, **not** a successful configuration apply. The executor must
add preconditions for every additional table or extension/CAS input it uses.

## Local checks

- Failing first: the snapshot integration tests failed with E0432 while the
  new API was absent; the previously recorded real first-apply failure
  (`Config holds no versions row`) remains the bootstrap baseline.
- `cargo test --locked -p ibcmd-config-apply`: 209 unit tests and the initial
  eight snapshot integration tests passed. The final snapshot integration
  run passed all 11 cases, including the three added validation cases.
- Final crate clippy with all targets and warnings denied passed.
- Strict OpenSpec validation passed with the pinned 1.6.0 tool.
- Required merge checks remain intact; full final CI and independent review
  are still required after integrating the planners/executors.

## Snapshot-only extraction guard

The later extraction from `c29c4252b` retains the physical snapshot API,
the independent historical oracle above, and the decision not to admit
configuration publication. The SQL guard also compares the same complete
physical projection in both directions. Its count, exact key/header and
payload digest, and transaction lock checks are unchanged; bidirectional
comparison closes the missing-row case even on a damaged table lacking
its expected key uniqueness. A synthetic regression first failed with
`Config is missing expected-minus-actual comparison` before the guard was
corrected, then checks all four configuration/service tables.
No live SQL or native execution is part of this extraction's regression.
