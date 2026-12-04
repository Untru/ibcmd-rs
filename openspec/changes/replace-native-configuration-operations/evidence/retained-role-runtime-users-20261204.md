# Compact assigned-user File controls and retained Role header (2026-12-04)

This is a data-preservation and source-header checkpoint, not general
assigned-user Role lifecycle admission. No user record or credential is
written by the product or committed to this repository.

## Successful independent runtime provisioning

The previous documented COM connection refusal was left unchanged. A new,
separate disposable clean-room File fixture was generated from the public
minimal scaffold, Catalog and common module, with two ordinary synthetic
roles. The initial operator role explicitly included conventional runtime
window and administration permissions. The ordinary viewer role did not
include administration. Both sources were created, strictly imported,
and applied by clean sealed `6a180047465f4` (SHA256
`4165102e4e99f3c9712f6f9a73bda5c8d6d0403865ceedd8a9e72afbc39a322a`),
with platform-discovery variables removed and empty PATH.

Only after own apply completed, the exact installed 1C `ENTERPRISE`
runtime exercised the documented `ПользователиИнформационнойБазы`
application API to create two synthetic users in the fresh owned database,
then confirmed each distinct role and the absence of the other role via
`Роли.Содержит`. Passwords were generated inside the runtime, never logged
or committed. No native source import/export, config apply, admin bypass,
or change to a pre-existing application/database was performed. The exact
runtime receipts are `AssignedRoleProbeOK`; the supported administration API
is documented in the [8.3.27 administrator guide](https://1c-dn.com/library/tutorials/1c_enterprise_administrator_guide_file_mode_8_3_27/).
The actual 8.5.1 runtime, not a differently registered COM build, verifies
its own result.

| Exact runtime | Source files / bytes | File bytes | Immutable File SHA256 |
| --- | ---: | ---: | --- |
| 8.3.27.2214 | 12 / 30122 | 3899392 | `97995973ac5d39daa5101f4d2704a0af9f9b6e478cb274c98f96a9c00dbf133c` |
| 8.5.1.1529 | 12 / 31237 | 3899392 | `e56f4bff7c6e9baa75e1ae4ed8d98efba23f0d9112961f1c246ee40c31a35373` |

The local laboratory receipts are `role-runtime-oracle-20261204-v2/<profile>/base-v4`
and `runtime-v4-out.log` (both log SHA256
`91d6ca077fb2171bd435159c134917ecbf3290ac8c309bebbb754a1250fde606`).
The physical File user relation has three rows, including the two users
whose intended roles were confirmed by the public runtime API. No assertion
is made about the identity or authorization attributes of the other row.

## Read-only physical compatibility and regression

The privacy-preserving `laboratory_preserved_data` example initially
refused verification of the real populated File indexes: the generic
nullable key codec admitted only the previously measured numeric message
component. A temporary, read-only observer compared entire stored index
keys in memory against synthesized generic candidate layouts, never printing
raw keys or any user cell. Both profiles matched **24/24** complete keys
only with the measured nullable collated variable-text layout and ordinary
nonnull boolean presence marker. NULL boolean was not witnessed and remains
refused. The observer was removed; the permanent tests use synthetic
generic table fields, not actual user records.

The new variable-text regression first failed with `nullable index encoding
needs native evidence`, then both new nullable tests and all 44 File crate
library tests passed. Independent read-only verification on each immutable
runtime fixture now checks all 71 nonservice physical table definitions,
7 rows and 29 complete index entries. The four user-security relations
were present; no raw identifiers, row values or hashes of individual
credentials were emitted. The input SHA256 stayed unchanged.

## Source header regression

An own canonical export from disposable copies of the actual populated
fixture exposed a retained Role Comment edit that was not faithfully loaded
by `6a1800474`; it refused before publication. The permanent source-header
regression independently failed with the old descriptor comment. The
schema-owned Role descriptor writer now changes only its bound header
fields at the measured payload position, keeping the entire private tail
and original identity. An absent source Comment preserves the retained
value, and a foreign UUID or unrecognized Role envelope refuses. All five
header tests pass. It does not change, decode or store a user's assigned
roles. Actual forward/reverse own application against the populated File
copies, all three backend security preservation proofs, and any Role
membership or administration-changing transition remain required.
