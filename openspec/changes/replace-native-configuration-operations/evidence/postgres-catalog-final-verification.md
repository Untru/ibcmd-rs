# Final-binary PostgreSQL catalog verification

This closes the explicitly recorded validation gaps of the catalog-guard
checkpoint. Production Rust, tests, manifests, policy and specification remain
unchanged from `f0de2568b38b85b1af97c754dba80c7cdbb8bf79`.
Only this evidence and its checkpoint link are added afterward.

## Successful structural recovery

Both identity opt-ins were repeated on fresh disposable clones of each
retained synthetic profile, 8.3.27.2214 and 8.5.1.1150:

| Scenario | 8.3.27 | 8.5.1 |
| --- | --- | --- |
| Displaced source array refuses; canonical apply and exact recovery succeed | PASS | PASS |
| Displaced postimage array prevents recovery; canonical recovery succeeds | PASS | PASS |

All four runs passed. They exercise successful structural publication and
recovery under the latest protected catalog snapshot, including the final
Preview allocation change. Source fingerprints, physical definitions, raw
row/array names and namespaces, and unrelated case-distinct control records
are restored and compared by the existing tests.

The exact final structural test executable has SHA256
`9be7df152a1ff325fc2c0954ddfd21dcdac86dca5cc7a8d0ba2b069a551a9609`.
It runs the existing two tests in `postgres_structural_live`; no new test or
production bypass was introduced to obtain these results.

## Final catalog matrix

The same 18 catalog scenarios were then repeated using the final checked
unit-test executable, SHA256
`db1d24d45a8b639361d5db7dad95dd0286112e6d4e4ee39b8ae5c5ed4ecce7ec`.
All 18 passed on the two profiles. This removes the prior pre-box/live-binary
qualification. The complete before/after dumps for all four denied
publications remain byte-identical. The matrix retains its real supported
DDL controls, preview drift, reserved type names and permission checks.

Together this final phase is 22/22 successful explicit invocations. Each
candidate process has an empty PATH. No native platform process, proxy,
new cache, SQL translation, grant or role/membership creation was used.

## Resource and cleanup proof

The runner created only one small SQL clone at a time. Every case checked
free space before starting, checked clone-plus-receipt size, then verified
no remaining client session and performed ordinary DROP DATABASE in finally.
A standard CHECKPOINT followed each completed clone. All 22 clones were
removed; original native references were not modified. The maximum measured
concurrent clone-plus-new-receipts footprint was 19,991,822 bytes, below the
100 MiB ceiling. No case approached the 700 MiB free-space stop threshold.

The additional immutable local manifest binds both final executables,
all 22 result logs, complete dump pairs, resource observations, immediate
cleanup and the unchanged production source. Earlier manifests and failed
diagnostic receipts remain unchanged historical checkpoints.

The server still has no security-label provider, so actual provider-backed
label mutation remains unmeasured. Populated migrations, their native
PostgreSQL RV/default rules and the full #817 goal remain open. This final
phase closes the guard's successful-recovery and exact-final-binary gaps;
independent component review remains required.
