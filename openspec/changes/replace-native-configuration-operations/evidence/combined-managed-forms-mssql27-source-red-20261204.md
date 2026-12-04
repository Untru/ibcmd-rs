# Combined managed Forms: SQL Server 8.3.27 source-body frontier (#817)

An own-only compact seven-family lifecycle was executed on 8.3.27.2214
using the integrated sealed candidate `3b7667df94b45f2d60316e2dfd77c1e6f51772b4`
(dirty false; SHA-256
`fecf2473cbf79e2eaa400576112a9bda95357101a3da3617bbbb814e22abecaa`).
The generated File seed is 4,096,000 bytes. Fixture gitlink:
`bb31bffce5a7c9f1cf3f296b529f96ebf640c6bf`. Exact runner SHA-256:
`ab1f608839d0d8529aa0822a2da235d07c6a0eca7f496f6e0d8f08005c439b03`.

Initial own create/import/apply/export and the four directed stages add,
edit-body, edit-descriptor-and-reference, restore all passed (28/28
individual family-state XML scores). Complete canonical source, physical
tables and definitions, packed DBNames, stage clearance, unrelated service
payloads, and repeat were independently checked. Native invocations: zero.

The fifth directed stage (removing each managed Form body while retaining
its descriptor and references) refused at the SQL Server source import's
strict preflight. All seven expected absent source body paths remained in
the proposed export; the diagnostic explicitly reported zero ConfigSave
writes. This demonstrates an actual missing source overlay removal route,
not an apply-planner or file size limit. The remaining two stages and
individual malformed-source controls were not executed. The owned SQL
database was dropped only after exact physical custody was rechecked, and
catalog absence was verified afterward.

The complete immutable aggregate receipt SHA-256 is
`1f65eae0459d1204780e5594147bdc27c4caf982d81a5db8f9c6597ca619bac0`;
the one profile receipt SHA-256 is
`d7d874aa37470fe10e053e01cf09bbf57ad85416f23311018c3b8550d30d9c22`.
The run is completed with `success=false`; it is not a green SQL Server
lifecycle, nor a claim of native comparison.
