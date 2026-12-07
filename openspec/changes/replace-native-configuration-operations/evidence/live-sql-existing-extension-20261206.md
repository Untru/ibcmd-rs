# Live SQL settled existing extension query, export, property and stage

Exact integrated source `5fa0cfe38aaa6d838293a64e65a418526e0eea24`,
tree `6f93ba8576548bd168a316071237dedcfd91954d`, own candidate SHA-256
`0b5524df37677e07c640ef9387fd715c80840aca3e00a9a43029cf17a9e58092`.
PostgreSQL 18.1 and MSSQL 17.0.1155.3 local authorized isolated connections;
candidate PATH was empty, settings/scratch isolated. Native invocations 0.
No credentials or raw graph are included here.

Fixture setup, **not a first installer proof**: after an own-created fresh
empty DB with unique name, the verified immutable historical synthetic
three-extension (nine CAS-row) graph was inserted only into the two empty
test relations. Its frozen index SHA-256 is
`dae62000f0dcf34a94ea5c2e9e45fde85c2f5a2ad1da3b27127e89ed97967f97`.
Exact CAS names, lengths, attributes, part numbers and SHA-256 were checked;
on PG exact registry rows, on MSSQL exact original graph/identity and new
server-allocated rowversions. All other relations and catalog were checked
unchanged. Every source or property operation thereafter used ibcmd-rs.

| Backend / exact profile | 3 list/info, named + complete XML and CFE save | Own 5 property/no-op controls | Named CFE no-op, complete import no-op and 2-peer stage |
| --- | --- | --- | --- |
| PostgreSQL 8.3.27.2214 | PASS | PASS | PASS |
| PostgreSQL 8.5.1.1529 | PASS | PASS | PASS |
| MSSQL 8.3.27.2214 | PASS | PASS | PASS |
| MSSQL 8.5.1.1529 | PASS | PASS | PASS |

Each cell proved:

- Registry list and all three named info queries retained the exact snapshot.
  A bundle with a declared distributed peer refused before creating output
  or changing the snapshot. Own property update changed only the selected
  record's measured envelope/epoch and requested value; repeat was exact.
  Active, unsafe-action protection, distributed-use and security-profile
  properties changed; already-true safe mode was an exact no-op. The
  synthetic named security profile was independently refused for staging
  without change, then the own property route cleared this test-only value.
  No server/user/authentication/security-policy settings were changed.
- Complete bundle published all three child trees, with protected separate
  report. The independently decoded frozen role and root graph, dialect,
  XML identity, active CAS SHA-1 and ConfigDumpInfo members were verified;
  each named export matched its complete bundle child exactly (three files
  per child, nine total). All three saved CFE packages loaded back unchanged
  through the own named stage route. All read/no-op operations kept the
  complete SQL table/header/catalog fingerprint.
- Complete unchanged import was byte/state no-op. Two independent authored
  root Version edits resulted in one own prepared ConfigCASSave publication;
  all retained Config/ConfigCAS/main-stage/Params/Files/schema/registry and
  unrelated rows/catalog remained exact. Repeat on prepared state refused
  without changing the stage. No activation or new registration is claimed.

Cleanup: each of the four unique SQL databases removed and verified absent,
all four MSSQL MDF/LDF paths absent; four scratch trees respectively
131,139,909 / 131,140,773 / 131,139,909 / 131,140,773 bytes removed and
verified. Earlier three harness attempts (empty census, already-equal
property, correctly refused named security profile) all removed their
disposable databases and scratch immediately; no retained test DBs.

Corrected cycle free bytes before/after (parallel builds affect figures):

| Cell | C | D | E | F |
| --- | --- | --- | --- | --- |
| PG 27 | 26272800768 / 26291220480 | 33262780416 / 33246003200 | 270586753024 / 270586187776 | 250000142336 / 249744932864 |
| MSSQL 27 | 26272800768 / 26272710656 | 33262780416 / 33262780416 | 270586753024 / 270586187776 | 250000142336 / 249870905344 |
| PG 85 | 26039558144 / 26076463104 | 33262780416 / 33246003200 | 270586064896 / 270586064896 | 252000858112 / 251854782464 |
| MSSQL 85 | 26039558144 / 26039422976 | 33262780416 / 33262780416 | 270586064896 / 270586064896 | 252000858112 / 251984179200 |

This verifies the measured settled named/local read, property and existing
nonstructural stage routes, not full initial registration, broader security
profile/managed modes, activation, or arbitrary structural changes. #817 and
#840 remain open; #903's activation acceptance remains distinct.
