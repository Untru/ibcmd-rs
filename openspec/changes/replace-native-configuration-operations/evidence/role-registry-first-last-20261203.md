# Role first/last registry class and optional-body oracle — 2026-12-03

## Reusable matched native registry evidence

The immutable native `initial-role-first-apply` manifest
(`ffe301d03a7b96cc4fae7baf14b7f43cbb329142929a3c5f39b4fd5fa8668b02`)
has three first-application controls per selected profile. Despite its
mode name, `empty-role` is **not** globally Role-free: it retains the
scaffold Role `CovTemplate`. The target `CovObjectRights` is absent. Its
scaffold Role exists physically as the 95-byte descriptor and no `.0`
Rights row, independently confirmed on both platforms.

The matching `rights-role` control adds exactly one registry record,
without adding a class: the Role class already exists at slot 4. The new
record occupies traversal position 10, is a direct root member, and has
flags `0,0`. All other semantic records and class IDs stay exact. The
`default-role` control's entire registry plaintext is byte-identical to
`rights-role` on the same profile. These first-state comparisons do not
prove an existing-state user security transition.

| Runtime | Target-Role-free registry SHA-256 | Populated target registry SHA-256 |
| --- | --- | --- |
| 8.3.27.2214 | `5031ab3242db205ea147bc44c95ea1cc59e3ac7cdf506f4d4c90c7d609175a24` | `ac833032e9f6a170182b03762f6492167aa5048cad4b0e3021fe96a36b138191` |
| 8.5.1.1529 | `b222f01c15f870f3f3a8d6c1fcb71aa905878b7f5c7049c188d504ef09f4b356` | `9c191f52e3b613abdc7fc22c079dd422c12d3301cddb97506bebc111c7617bb6` |

The reproducible `role_registry_first_pair` example reads these complete
native registry rows and actual source descriptors. It determines placement
from source membership and the old declared Role predecessor/successor,
not from the expected target bytes. Existing `si::place`, `insert_records`
and `edit_records` reproduce the entire new registry and reverse to the
old registry respectively, exactly on each profile: 18 classes unchanged,
34 → 35 records. The example also verifies first-use class order and unique
record identities. Standalone Rust 1.95 test binary SHA-256
`b1520859d0bda16d98f20a1dce27b236bf9a9b18913d5515e03636e0bf1cd672`.

## True first/last class and optional-body controls

Two other previously successful generated native first-publication controls
are truly Role-free, with the existing `Catalog.CovTemplate` rights target
and empty user/extension-registration tables. Their registries contain 21
classes with no Role class, all in first-use order. Their exact manifest
hashes are:

- 8.3.27.2214: `82725a62dc6c79118e2ab972aa68ff893a2592dd640e20bf416441d9e6222dd4`.
- 8.5.1.1529: `8be74114ce30c231482101839adf7a3d3f119c66648369a8d1fa981c83e957c8`.

The expanded `tools/native-role-lifecycle.py` now binds these frozen sources,
database and snapshot hashes, checks the donor Role identity does not occur
among the role-free descriptors, and composes the donor Rights body against
the existing declared Catalog. Last-role removal and removing both roles
clear the actual native root membership; the latter also clears its default
reference. Addition of a body to the retained empty scaffold Role verifies
physical absence of the active body, not merely a missing XML path.

Both the read-only plan behavior (the default, without `--execute`) and test-only
materialization ran with actual frozen controls: **30/30** exact planned
path sets and generated tree hashes, including the additional first/last,
default and retained-empty-body controls. The old source inputs, descriptor
identity and native database/snapshot hashes remain unchanged. No native
process was launched and no laboratory output was written.

The conservative full File run space preflight reported 16,168,939,520
free bytes, 16,106,127,360 mandatory reserve, 1,253,529,608 retained
allowance, 17,401,256 transient allowance plus 2 GiB for one fresh serial
native cache: estimated peak 3,418,414,512 bytes, margin -3,355,602,352.
This is an execution budget estimate, not a product size cap or a measured
maximum. The script refuses before creating a run directory if ineligible,
and rechecks actual space before every invocation. SQL follow-up retains
the separate 20 GiB reserve.

## Reproducible complete physical snapshot reader

The original frozen `service-reader` binary/source still exist and remain
immutable (binary SHA-256
`f4379ece166d8247d779a96483122c6a7b37252c259c444cf2c55e350ce30df9`;
source SHA-256 `7200a0e1c8f607c3ba12c855cdc2824dd79658e220cbbce292af810fd575e601`).
The new tracked `laboratory_file_snapshot` example preserves its JSON
shape, lexicographically sorted physical service part keys and native
table record order, while refusing output overwrite. It uses existing
dependencies and the current measured File collation implementation.

Read-only actual comparison of ten exact native controls (the six initial
Role cases, two extended Role cases and the two truly role-free cases):

- 10/10 database page geometry, 810/810 complete service physical parts,
  750/750 table definitions, field lists and 840/840 physical rows exact.
- All 750 security/data census hashes exact; no absent/failed table read
  was mistaken for an empty table.
- All 750 previously unsupported `en_US` index verification diagnostics
  now represent successful real verification, 820 total key entries.
  This is separately classified, not a normalized or suppressed difference.
- The existing output refusal and frozen donor/snapshot integrity checks
  pass on every case. Full JSON never enters the repository.

Standalone test binary SHA-256
`9898015f135f74bbd7d3117671d92d80a84bcc8f95aa1528f38da26360ead123`;
source SHA-256
`197ba6684b8c042d679bbee438a792474ef2ebd3a5edd73b2a623b1f7e326dd6`.
Rebuild the two examples from the project:

```text
cargo build --locked -p ibcmd-config-apply --example laboratory_file_snapshot --example role_registry_first_pair
laboratory_file_snapshot <disposable.1CD> <new-snapshot.json>
role_registry_first_pair <initial-role-control-root> <role-free-27-case> <role-free-85-case>
```

Bind the new executable's SHA-256 explicitly when invoking the native
oracle. The existing donor replay remains pinned to its original reader
and diagnostics; neither its comparison nor any mandatory baseline is
changed here. Actual native same-stage first/last-class, optional-body and
assigned-user transitions, candidate structural publication and live SQL
acceptance remain required.
