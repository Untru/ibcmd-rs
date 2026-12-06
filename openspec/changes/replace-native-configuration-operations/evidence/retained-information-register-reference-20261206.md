# Retained independent InformationRegister membership (#817)

The existing typed retained-register implementation at
`ea139c415f1ccde3cad57d35823c2876397bc4e1` already admits the
declared ordinary independent nonperiodic register contract. The new
File regression exercises the existing behavior; it does not widen
admission or claim a new native measurement.

## Populated File coverage

Public fixture pin `0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`.
`cargo test --locked -p ibcmd-config-apply --lib retained_information_register_own -- --nocapture`
passed both tests (2 passed, 0 failed) with each test running both exact
profiles (8.3.27.2214 append-only / 8.5.1.1529 exact allocation).
No native 1C executable was used. The prior string-only scenario is
retained; the second case uses a real populated Catalog row as the
retained direct-reference value.

- Add the first own attribute to populated dimension/resource rows. The
  reference has a 16-byte binary physical value, an all-zero initial
  default and the exact CatalogRef XDTO property.
- Preserve all row counts, keys/index definitions, dimension/resource
  values, nonzero surviving reference and unrelated Catalog row while
  adding, populating and retiring another attribute.
- Require exact deletion markers, unchanged descriptor and physical
  preimages. Refusals do not change the File image or previous backup.
- Restore the actual pre-deletion backup to a disposable File copy and
  reapply the original pending stage. The complete DBNames, register
  definition/indexes, values, registry bytes and XDTO match the directly
  applied postimage; repeating the settled reapply does not rebuild.
- 27 append-only allocates above the published maximum after retirement,
  keeps the old ledger entry and refuses reuse of an identical retired
  UUID. 1529 historical reuse remains an explicit unchanged refusal;
  this is not evidence of native register-specific retirement lifetime.

The resource and reference-member types are already within the initial
register and direct-reference evidence boundaries. No new type, role,
allocation mode, backend or descriptor family was admitted here.

## Preregistered SQL custody

The existing `tools/own-retained-physical-owners-sql.py --register-only`
runner has a complete populated register add/retire/recovery path. Its new
`--run-id` option deterministically declares the exact disposable root,
database names and MSSQL physical directory paths before any creation;
PostgreSQL confirms the actual server-owned location via its catalog. The
existing per-database catalog absence, connection and physical ownership
checks continue to control creation, snapshot, recovery and drop.
`python -B tools/test-own-retained-physical-owners-sql.py` passed all 35
tests, including deterministic distinct names and refusal of invalid UUID
or repeated identities. Run IDs are not reusable over an existing root.

## Completed SQL execution matrix

The sealed binary at `92b1c2f33882d6d28d3f03da12376059edaf4bc2`
reported a clean embedded build. Binary SHA256:
`ad8d285a058b7c3f2bb9801ab9e56791dd7a530e4282a2a79aae7ee1519da563`.
Runner SHA256:
`9ef25c37b755f89cb95dfd6c35c885957b3a955485bc7a36b0a14754f2e864fb`.
The run used the pinned public fixture, synthetic rows only, a 3 GiB per-case
peak allowance and a 20 GiB free-space reserve:

```text
python -B tools/own-retained-physical-owners-sql.py --binary <sealed-binary> --binary-sha256 <above-hash> --commit 92b1c2f33882d6d28d3f03da12376059edaf4bc2 --fixtures <pinned-public-fixture> --register-only --run-id 46385ab63b934c24a0bbe6c01ae75956 --execute --confirm-owned-targets
```

This invocation exited successfully; `manifest.json` records `complete=true`,
`native_invocations=0`, and `recovery_scope=all`. Aggregate manifest SHA256:
`7328ed82c41a9acb54b1d2b49a7c406882ed8fa48926cf60f3074f7fd75bcd77`.

| Backend | Profile | Result | New field | Populated rows | Receipt SHA256 |
|---|---|---|---|---|---|
| MSSQL | 8.3.27.2214 | passed | Fld60 | 2 | `fcc7433d3c371b60f9a095974cadbaa30516057faaac48802c853d3b491eaccb` |
| PostgreSQL | 8.3.27.2214 | passed | Fld60 | 2 | `6929eabb6e2767aa634d9c7593db81b537abc6f95c5735e1180dfa0424e65bc6` |
| MSSQL | 8.5.1.1529 | passed | Fld58 | 2 | `5449ba7c5825378ed1af551aec8c41c968089b24be3dedeb144c94907a6c3667` |
| PostgreSQL | 8.5.1.1529 | passed | Fld58 | 2 | `a90d8c3b9f04c9361abbe4c456e66d94fea2708e73dcf885f689bcb26e0dcf69` |

The four receipts record 219, 361, 219 and 361 checks/operations respectively,
including custody and recovery (not 1,160 individual tests). The actual
physical schema, key/index definitions, retained dimension and resource and
nonzero surviving reference values were protected. Each case adds the new
zero-default reference, populates it, retires it and verifies restoration of
the exact registry and NamesTables bytes and XDTO XML. The retired DBNames
entry remains in the allocation census. The canonical source is regenerated
and compared across the transitions. Each case verifies staged-cache delta,
unchanged unrelated Catalog data, no-op repeat in both directions, actual
backup restoration and replay, and a deliberately refused physical key
drift with an unchanged preimage. PostgreSQL finalization is checked as part
of the sequence. The four SQL cases and the two File profiles complete the
six-backend/profile matrix for this specific cohort, without production
code changes or any platform executable invocation.

This is not evidence for 1529 historical UUID/name reuse, other register
roles or descriptor families. Those remain outside this acceptance.

## Cleanup

The File, Python, policy-gate, sealed-build and SQL-run cycles used unique
temporary namespaces. All eight scratch namespaces were verified absent.
The four SQL cases were run sequentially; all four receipts report complete
scratch removal, candidate drop and verified catalog absence. Independent
catalog and physical-directory checks confirmed no candidate remains.

| Synthetic database | Measured database bytes before drop | F: free before case (bytes) | F: free after case (bytes) | Cleanup |
|---|---:|---:|---:|---|
| `ibcmd_rs_autonomy_817_de31828f` | 67,108,864 | 262,658,715,648 | 262,530,269,184 | dropped; absent |
| `ibcmd817_registry_4506fd0d` | 11,130,559 | 262,530,269,184 | 261,802,942,464 | dropped; absent |
| `ibcmd_rs_autonomy_817_35100ae7` | 67,108,864 | 261,802,938,368 | 260,528,889,856 | dropped; absent |
| `ibcmd817_registry_07d0b94c` | 11,187,903 | 260,528,885,760 | 254,480,338,944 | dropped; absent |

The host has concurrent users of F:; these readings are observed free
space, not a per-case attribution. Only the aggregate compact manifest and
receipt/log evidence (655,874 bytes) was retained. The owned build cache
(2,554,946,833 measured file bytes; 2,712 files) was then cleaned and its
directory verified absent; F: free before and after that operation was
255,233,306,624 and 257,477,992,448 bytes respectively. No source export,
raw database or disposable test database is committed. The overall #817
checklist remains open.
