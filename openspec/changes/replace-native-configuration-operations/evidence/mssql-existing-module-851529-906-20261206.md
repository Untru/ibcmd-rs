# Exact 8.5.1.1529 own portable existing-module functional acceptance

This is a separate own functional capability, not the generic
`mssql.config.apply` native-equivalent admission. The retained native-origin
exact SQL storage/initial publication observation is in
`initial-mssql-851529-20261203.md`; the existing portable module semantic
contract was proven on both File and PostgreSQL profiles. The candidate below
passes exact live SQL execution and rejection; integrated merge CI remains
required.

Live #904 established valid four-row selected-stage import, exact reset,
unchanged document, separate/combined XML+CF creation and readback on the
exact 1529 profile; actual apply refused the undeclared general capability.
`8af5c0995` independent synthetic route RED was the same missing generic
capability, not a compiler or fixture error. No native process was invoked.

## Own candidate and actual SQL Server acceptance

Tested commit `4f2db5c1c7866763377e47ce84867a93c517d65a`, binary SHA-256
`b77c4e22752f2f501252a54bd3b0d22f62c9eb2dfbc0afccaeafbf21f7e383df`,
MSSQL Server 17.0.1155.3 locally, exact profile 8.5.1.1529. Direct client,
candidate PATH empty, isolated settings and temporary bases; no native tool.
TLS trust was limited to the local test connection. Tests `exact_851529_`
2/2 and `initial_85_dynamic` 1/1 passed; strict Clippy for
`ibcmd-config-apply` and `ibcmd-mssql-live` (all targets) passed.

Real sequence, using the small generated common-module/catalog/document and
resource fixture (15 source files, excluding only ConfigDumpInfo generation
for tree comparison):

- Separate create, XML import, save of prepared CF, export, apply and active
  export; staged/active tree identical. Config=17, ConfigSave=0, Params=23.
- Combined create/import/apply and create/load/apply, active readback exact
  against the separate XML route. Query inventory/status/objects, generation,
  check, settled repair, empty registry/separator and apply repeat passed.
- Seeded exactly one ordinary document row. A real valid metadata-descriptor
  stage was prepared; apply rejected with the typed-transition boundary, not
  a generic missing capability. Complete SQL fingerprint and application row
  unchanged; reset restored the exact preimage.
- Invalid selected owner rejected unchanged. Valid selected module stage had
  exactly `6d1c2a0e-1cd0-4f00-9a00-000000000001.0`, `root`, `version`, `versions`;
  effective generation and status changed, while the unselected descriptor
  was unchanged. Reset and repeat reset restored full Config/ConfigSave/Params,
  column/index fingerprint, generation and seeded application row.
- Restage and own portable apply passed. All 15 files matched prepared export;
  compared with original active export only the selected BSL differed. The
  seeded document row remained byte-identical; repeat apply unchanged.

Cleanup: three uniquely owned disposable databases, each 16,777,216 allocated
bytes, and all six MDF/LDF files verified absent. Own scratch (161,848,454
bytes including the disposable binary copy) deleted and absence verified.
Free bytes before/after: C 28,685,852,672 / 28,683,014,144; D
33,263,304,704 / 33,263,304,704; E 270,444,773,376 / 270,443,565,056;
F 242,476,822,528 / 242,358,685,696 (other parallel builds were active).
The single candidate build cache remains only for the next integrated cycle.
