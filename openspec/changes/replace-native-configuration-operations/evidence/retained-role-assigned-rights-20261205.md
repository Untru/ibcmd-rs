# Retained Rights with genuine assigned users (#817)

## Failing-first runtime control

The clean candidate `40cd0397a14828a161f4b907c79cfdca87b724d9`, SHA-256
`79ae133e9a7b5151e7f97e3a3dcb176ab7c90066ddc160689259c7702ad7aa93`,
was exercised on two fresh owned File controls (8.3.27.2214). Each own-only
initial publication created the synthetic application, ordinary Enterprise
runtime provisioning created the synthetic users, and a normally authenticated
viewer observed the expected positive or negative Read/View decision.
Changing just the retained Rights body then refused with
`Role lifecycle requires the separate assigned-user security transition`.
Both refused stages stayed byte-identical. Both test trees were removed
immediately (29,254,448 inventoried bytes). Manifest SHA-256:
`dab1d8e54eb09c7de8453bee6d87f25ed1ac210a86272acc80629766e207bd5e`.

## Source-bound preserving route

The [design](../design-retained-role-assignments.md) distinguishes a pure
retained Rights-body change from membership, descriptor rename, default
reference and other transitions. It requires verified actual security
relations, the complete typed graph and unchanged Role identity/body
membership. File and PostgreSQL use their existing locked complete
preservation mechanisms. MSSQL compares each of the four security tables'
complete row multiset and full selected physical catalog before and after the
ordinary write, inside one transaction, with no row-content or digest
export. The separate unclassified assignment-changing routes still refuse.

The unit suite `cargo test --locked -p ibcmd-config-apply --lib role_`:
12/12 passed, including populated retained-Role admission, unchanged
schema/service proof, negative occupied membership/default cases, and SQL
pre/postcondition placement inside the same transaction.

## Actual assigned-user File cycles

Clean candidate `9ce98747e6675ad215c922934218636090de682e`, SHA-256
`93f4102e966c79f2e6984e629d60461fdf3fd3e918cd79e04b523b1ee7978eb1`.

```text
python -B tools/own-role-runtime-permissions-file.py --binary <sealed.exe> --binary-sha256 <sha> --commit <commit> --compare <sealed-counts-only-comparator> --compare-sha256 <sha> --retained-edit --execute --confirm-owned-targets
```

| Runtime | Initially granted: grant → revoke → grant | Initially revoked: revoke → grant → revoke |
| --- | --- | --- |
| 8.3.27.2214 | PASS | PASS |
| 8.5.1.1529 | PASS | PASS |

All four complete cases (eight directed retained publications) passed.
Every direction checked canonical XML, ConfigDumpInfo identity and only
the Rights generation change, byte-identical no-stage repeat, and a fresh
normally authenticated viewer's actual Read/View result. The counts-only
comparator verified the exact unchanged 67 nonservice relations, six rows,
25 index entries, all four security relations and all three user-table
rows. The runtime sessions did not perform any configuration source I/O.
All four owned scratch trees were removed immediately: 73,308,880
inventoried bytes. Manifest SHA-256:
`61af1f5f1300cb5600fd6b77816f20df99e726be4fa057b780c1db92cb0164df`.

## Retained SQL controls without assigned users

The same initial candidate passed both PostgreSQL profiles but both MSSQL
cases safely rolled back on SQL Server error 213: the selected security
catalog census incorrectly consumed a four-column first-boot identity
query as a two-column digest/census. All four owned databases were dropped
and 29,744,429 scratch bytes removed. Manifest SHA-256:
`5c2334333bf0e5219ee6a3a24a135c8449b38a358b23388bb281328880d54919`.

The narrow correction `2ff3027e1c3559b78fa4ce3e578590b1abd3e9f8` uses the
complete selected-relation catalog query (digest and exact table census),
without altering the File/PostgreSQL proof. Clean final candidate SHA-256:
`c3d85f57f673c362162a7e7cec05ad10620d37ca16c576737026ae7c64b03453`.

```text
python -B tools/own-retained-registry-sql.py --matrix roles --case rights-edit --binary <sealed.exe> --binary-sha256 <sha> --commit <commit> --execute --confirm-owned-targets
```

| Backend | 8.3.27.2214 | 8.5.1.1529 |
| --- | --- | --- |
| MSSQL | PASS | PASS |
| PostgreSQL | PASS | PASS |

The corrected single binary passed 4/4 no-assigned-user Rights lifecycle
cases (234 recorded steps), including exact source, catalog/nonservice
preservation, reverse and repeat. All four disposable databases were
dropped and verified absent; 32,864,181 scratch bytes removed. Manifest
SHA-256 `42066f71c5c0318165c1a9e4bc643e2ac0fecfee956f989075bf9b0fff498099`.

The SQL assigned-user driver now supports ordinary synthetic viewer
authentication across the same Rights edit. Read-only preflight binds four
isolated backend/profile cases, exact build identity and reserve without
creating a database. Its live populated-user matrix
is not yet claimed: a previous 8.5.1 MSSQL synthetic registration still
exists, and ordinary administrative removal had refused. A read-only
recheck confirmed the owned registration, database, 64 MiB allocation and
zero active sessions. No alternate authentication, security setting change
or deletion of a registered database was attempted. Further assigned-user
registration cycles wait for authorized removal; no-user SQL and File
work can proceed with their separate verified cleanup paths. Assigned-user
SQL acceptance, assignment-changing membership/default transitions and
other #817 families remain open.

## Final local verification and cleanup

`cargo xtask affected --base 4bcb2d4c6` selected config-apply and the
later merge gates. `cargo xtask check --base 4bcb2d4c6` passed all four
steps, including Clippy and root compilation, and 486 tests with zero
failures (47 existing explicitly selected/live-only tests ignored).
The physical adapter policy and strict OpenSpec passed, with all old
baseline entries retained and one empty new file entry. The full CI and
independent final review remain required. Check log SHA-256
`b6eb7c94e6e1ad7de4b2ef4ca251dcc2e2dd2da40b9b228d6afc5afc8cc0e234`.

After the last test ended, the uniquely owned build target and empty
temporary directory were removed and absence verified. The build target
contained 5,866 files (3,683,193,505 logical bytes); measured E: reclaimed
3,263,508,480 free bytes. No other process was using the target and no
reparse points were present. Compact manifests and logs remain. Cleanup
receipt SHA-256
`b8c80a284a11aa707cb69379963201ffa37359570af0af24243901a6195fa9eb`.
