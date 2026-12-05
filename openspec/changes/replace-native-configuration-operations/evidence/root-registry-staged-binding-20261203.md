# Stored descriptor and stage binding for root registry lifecycle (2026-12-03)

The registry byte editor is now bound to a complete closed descriptor graph
and the actual stored Configuration layout, reusing the same graph reader
for existing Role Rights validation. The test-first generated cohort was
red at `21c6d83e3` (`existing root registry needs closed descriptor binding`,
0 passed, 1 failed). During implementation the 8.5 profile exposed another
existing Role inventory defect: the root PaletteColor collection is present
in the shared collection mapping outside `ROOT_COLLECTIONS`. The graph
reader uses the same mapping as the initial compiler and verifies the
separate owner chain. Its Role inventory now accepts that full graph.

Each added or removed leaf is checked against its complete original stored
AST via the closed compiler, including its class, header, unique name,
inline/generated/contained identity aliases, physical auxiliary rows and
version census. Removed records must exactly match the verified old
descriptor's native registry rendering before editing. Unknown bodies,
missing versioned Rights, unrelated stored row changes, stale record names,
and missing or ambiguous targets refuse. A retained empty Role and a Role
with a valid body carry distinct explicit security facts. WebSocketClient
is always a runtime transition, with the predefined flag explicitly read
from its verified raw descriptor.

The native cohort's non-service table census was rechecked. On each runtime
the `_WEBSOCKETCLIENTS` core relation changes from zero to one row; five
other physical table definitions differ only in records/index page
locations (not logical fields, indexes or application rows). The original
17 DBNames/SI comparison did not imply that no runtime records changed.

## Actual native control graphs, not regenerated expectations

All original immutable source, database and readback receipts from
[root leaf registry transition](root-leaf-registry-transition-20261203.md)
remain the input. Independently initialized first-state controls contain
two different raw CommonModule body rows per pair despite unchanged
authored module paths. The direct full-map membership projection correctly
refuses those unrelated physical changes. The research example
`role_registry_first_pair --closed-cohort <profile> <before> <after>`
constructs a **derived membership-only overlay** for each direction using
the other control's exact selected descriptors and root and retaining all
unrelated raw rows from the input generation. It requires any unrelated
physical difference to bind a retained CommonModule's declared Module asset
route; it does not compare those differing module payloads as equal or
normalize them in the product. The target registry remains independent.

| Profile | Control | Added leaves | Role security | WebSocket runtime (predefined) | Separate root property change | Entire registry forward/reverse |
| --- | --- | ---: | ---: | ---: | --- | --- |
| 8.3.27.2214 | Descriptor cohort | 35 | 0 | 5 (1) | No | Exact/exact |
| 8.5.1.1529 | Descriptor cohort | 38 | 0 | 5 (1) | No | Exact/exact |
| 8.3.27.2214 | Populated Role | 1 | 1 | 0 | No | Exact/exact |
| 8.5.1.1529 | Populated Role | 1 | 1 | 0 | No | Exact/exact |
| 8.3.27.2214 | Added default Role | 1 | 1 | 0 | Yes | Exact/exact |
| 8.5.1.1529 | Added default Role | 1 | 1 | 0 | Yes | Exact/exact |

Cargo-built example SHA-256
`66fdbb95202edb4539088917f99afccdf23620af56630c2874078563b9e0b5de`.
These are exact registry projection comparisons from actual stored native
descriptor graphs, not same-stage apply measurements. No new native
process ran and the independent native controls were unchanged.

## Binding the actual portable stage

`project_root_registry_stage` obtains the complete active and staged
logical rows from the captured `ConfigurationSnapshot`. It ties the
computed version delta to the actual physical row census, checks changed
entries have their stage rows, binds the explicit deletion names and their
wire kinds to the affected root leaves, and records the original physical
snapshot fingerprint. It preserves the complete `root` shell comparison
outside the actual slots identified by the schema reader. A default Role
property edit is explicit even with no change to registry bytes. The
operation does not publish any rows or authorize security/runtime changes.

Permanent tests run the addition against a compact complete sparse stage,
and the real owned File CLI source removal with default Role clearing on
both exact profiles (empty platform PATH, compact public fixture). The
actual File stage contains the removed descriptor and optional Rights
deletion identities; the projection returns both, flags the separate root
property and Role security transition, and leaves the File image exact.
Omitted stage data, corrupt Rights and unrelated invalid bodies are negative
controls. The previous Role source-stage gate and failure atomicity remain.

Verification commands: `cargo test --locked -p ibcmd-restructure-engine
--test bootstrap registry_only::` (8 passed); `cargo test --locked -p
ibcmd-config-apply --test first_publication
adding_role_has_no_active_body_but_validates_its_complete_effective_graph`
(1 passed); `cargo test --locked -p ibcmd-rs --test integration
--no-default-features file_infobase::default_role_source_stage_clears_the_pair_and_removes_the_bound_role`
(1 passed; both profiles). The three new policy files have empty occurrence
registrations; each of the previous 459 baseline entries is unchanged.

Real same-stage native publication, assigned-user security, runtime rows,
general mixed structural transitions, and SQL execution remain open.
