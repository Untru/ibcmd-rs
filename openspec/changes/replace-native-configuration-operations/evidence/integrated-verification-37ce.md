# Integrated PostgreSQL recovery safety and candidate cycles

## Candidate and required gate

The checked production source is the clean commit
`37ceef1fecf83fe2a4c991c186e2644c3890cc1c` (the evidence-only update
following it does not change production code). `cargo xtask ci` completed
all 43 steps: formatting, pinned public corpus and native generator,
governance/policy, strict OpenSpec, workspace clippy, Python gates, strict
SQL trace, full Coverage generator, schema, workspace crates, root
integration and library suites, bounded observers and temporary-directory
cleanup. CI log SHA-256:
`7d0c09f6aa371c9c7b6fe0065d0330316cbf1beebf35e2f5c1bb6bbe437a85a9`.
Release build, release SBOM/audit and native release micro-corpus are not
claimed as part of this local gate.

A fresh labelled candidate was built with
`cargo build --locked --profile dev --no-default-features --bin ibcmd-rs`.
Its SHA-256 is
`ced6443067c54ce7bc4973638f087b9684302b343f3a4d970765b4d5e7294358`.
The embedded build-info commit and clean flag matched the frozen source,
including with attempted runtime override. The production candidate did
not include the native oracle feature. This development binary is for the
small acceptance cases, not a release/corpus-performance claim.

## Fresh candidate acceptance

| Scope | Cases | Evidence |
| --- | ---: | --- |
| PostgreSQL first publication/recovery, both profiles | 18 | Ordinary apply/repeat/exact recovery; sixteen postimage change refusals for row/array type annotation or identity, index/table/column annotation, replica identity and extension dependency |
| PostgreSQL represented empty-table structural apply/recovery, both profiles | 2 | Exact stage, full export and repeat, changed-data/corrupt-artifact refusal and exact restoration |
| PostgreSQL/MSSQL compound create/import-or-load/apply/save/export/repeat | 8 | Both 8.3.27.2214 and 8.5.1.1150, XML and CF routes, complete exported inventory and matching bytes, repeat storage exact |
| File represented S1 row-version migration | 4 | Both measured profiles, reuse and canonical-add variants, full application facts and export, exact full staged-file backup, repeat and restored reapply |

All 32 cases succeeded, with exact checks on their documented postconditions.
All 24 PostgreSQL and four MSSQL owned disposable databases were removed;
their exact names were independently queried read-only and all were absent
(cleanup receipt SHA-256
`b3b269959991af76accc02401c6f54f1ce6d94e35ae74a7b2bda123684e0197b`).
The MSSQL lab helper precreated the empty owned databases to place their
data files on the intended volume, as in the prior integrated checkpoint.

The completed combined manifest SHA-256 is
`5ea46b98068232a633404693f13ee3c5f4b6b1dcd56aae0d25f65c09b3473b97`.
The four case manifests are independently bound in that receipt:

- First/recovery: `5b3dcb38ebd0c97c93842c0a7668bb80557961a43f122a4371895352ee72c1b2`.
- Empty structural: `0c38426cc5fbde00c2cb96fe6f0863baa9d616b5ca3dbc5a60baccc9b30cc5a3`.
- SQL: `6c49cec5881d1bbd2ba5911c71b402d81087b39a314ff0ee78fa1c27ad8f4024`.
- File: `3341ccb0f7946064cbe75e3fc294afde6b63d03e6b9b815c141b653a203dc261`.

## Native-process observation and refused runs

Candidate environments remove platform discovery overrides and set PATH empty.
The acceptance monitor independently sampled descendant processes 4,998
times, checked 482 retained process identities and lifetimes, and observed
no native platform or Java process. Thirty-seven short-lived sampled
processes disappeared before a query handle could be opened; all 37 had
the expected `psql.exe` name, not a platform executable. Polling cannot prove
absence of a process that starts and exits between samples. The compile-time
feature exclusion, isolated candidate environment and measured source paths
are separate evidence.

An earlier monitor used a persistent set of numeric process IDs. It wrongly
attributed two later processes to a candidate PID after the synchronous
candidate call had already returned and the following `pg_dump` had
started. The retained exact timing analysis proves neither could be a
child of that terminated process. The subsequent monitor retains query
handles and verifies that each attributed child's creation falls within its
actual parent's lifetime; it does not exclude `rac` from the prohibited list.
The failed observation and correction remain immutable (analysis SHA-256
`7670e72a21cbe229b4d417108b086226764b2ad642e14fe0bf608fd1df5f6c03`).

One subsequent fresh SQL matrix was refused by a transient PostgreSQL
`55P03` persistent-catalog lock conflict. Its disposable database was
removed. After the catalog became idle, another complete fresh matrix passed
without relaxing any lock or type/identity safeguards.

## Independent component review

The initial PostgreSQL index/catalog reviewer found two real issues: the
missing automatic index extension dependency and version-specific catalog
columns. The corrected implementation was independently rechecked on exact
current production source, including the six live negative regressions and
the PostgreSQL 18 optional-column proof. The same reviewer approved both
corrections. Review report SHA-256
`6bd8657433690680be38f134c91f166788f2bc375397a28c15f2f88935552c9b` and
review manifest SHA-256
`fadf13716c5d5d2baf638f509a2f470414afe7b64f43b95723349342db4e4400`.

This closes only the measured initial/empty PostgreSQL catalog/index
recovery safety increment. Populated restructuring, all configuration
families, file/SQL full round-trip, extensions, other platform profiles and
complete #817 acceptance remain open. No PostgreSQL 17 live or release
performance claim is made.
