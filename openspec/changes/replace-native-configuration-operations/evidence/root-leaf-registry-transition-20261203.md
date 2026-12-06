# Shared root-leaf registry transition (2026-12-03)

The existing registry editor could add records, but class canonicalization
strictly refused a class with no remaining references. The permanent new
test `removing_last_leaf_class_remaps_retained_records_without_touching_tails`
reproduced that refusal with 12 classes, before the implementation:
`registry contains an unreferenced class` (0 passed, 1 failed).

The shared `si::transition_root_leaves` operation binds the complete ordered
old root membership and effective membership, validates the canonical old
class inventory and complete depth-first traversal, and derives insertion
anchors from the effective root order. The previously measured native
record editor removes only explicitly removed leaf members and writes the
new bound descriptors. Only this verified edit may discard newly unused
classes. The original strict canonicalization still refuses stale or
unreferenced preimage classes. The resulting class ranks are computed from
first use, and unrelated records retain their identities, parent, names,
synonyms, flags and byte tails, even across decimal-width changes.

The combined transition supports first/last classes and additions/removals
in one operation. Missing, duplicate, changed-class or reordered retained
membership, unknown parents, duplicate descriptor identities, a non-leaf
removal and colliding new child identities refuse. This is a shared
registry projection, not permission to publish security or application
state, and does not replace the existing structural planner's admission.

## Independent stored-root evidence

The original immutable registry-family native cohort manifest
`1e7885aca063e88f99a46a7dc48a8656e387c81aa3e0350b2fd241dbf5d3867b`
contains two auxiliary controls and mixed first-publication references.
The reused 27 auxiliary control's original manifest
`bf2f182585a37d6ad8661db584c187e180dac93e32a9db82fc33c34d490a7e0e`
was checked as well. All four exact source hash maps (34/69, 34/72 files),
applied database hashes and complete readback JSON hashes verified against
those receipts. In each pair all non-root original source files are
unchanged; only the registry changes among the 16 SI cache payloads and
DBNames. Added descriptor families: DocumentNumerator, EventSubscription,
FunctionalOptionsParameter, HTTPService, Interface, SessionParameter,
StyleItem, WebService, WebSocketClient, XDTOPackage and, on 8.5, PaletteColor.

The read-only example obtains class identities and ordered membership from
the actual stored Configuration descriptor (`configuration_service_facts`),
and new record names/synonyms from the independently retained authored XML.
It never uses the expected registry's record order, class ranks or fields
as input. It checks the entire resulting raw inflated registry against
native, then reverses the transition and requires byte-exact old registry.
The same operation was exercised on the two matched initial Role controls
(where the Role class is already present).

| Exact runtime | Native control | Root members | Registry classes | Whole registry add/remove |
| --- | --- | ---: | ---: | --- |
| 8.3.27.2214 | Descriptor cohort | 16 → 51 | 15 → 25 | Exact / exact |
| 8.5.1.1529 | Descriptor cohort | 16 → 54 | 15 → 26 | Exact / exact |
| 8.3.27.2214 | Role | 25 → 26 | 18 → 18 | Exact / exact |
| 8.5.1.1529 | Role | 25 → 26 | 18 → 18 | Exact / exact |

Standalone Rust 1.95 proof binary SHA-256
`7f83e63f703f0ec43a81d1f0237ea0558480c1fc0eb30f925104b7fcafebbd7e`.
The actual new unit harness (`si::classes::tests::`) had 10 passed, 0 failed,
including the red-first test, mixed changes and malformed preimages.

Reproduce the independent first-state control comparison:

```text
cargo build --locked -p ibcmd-config-apply --example role_registry_first_pair
role_registry_first_pair --cohort <old-native-case> <new-native-case>
```

This is evidence of a reusable registry byte transformation spanning 11
descriptor families and Role; it is not a claim of their complete existing
apply lifecycles. Production admission requires the same-stage native
service/security measurements, SQL/File publication, failure atomicity and
the associated backend and runtime acceptance. No fixture or parity
baseline changed and no fresh native process was launched.

The native lifecycle harness now also accepts `--matrix registry` or
`--matrix all` (the existing Role-only default is unchanged). It verifies
the original cohort manifest and the reused immutable auxiliary manifest,
every retained input file, complete physical readbacks and exact controlled
leaf-only source delta before running. Both native directions on each
runtime retain before/staged/applied/repeat snapshots and the independent
first-state control hashes. The actual read-only `--matrix all` invocation
validated all **34** planned native existing-stage cases, including 36/39
changed paths (root plus 35/38 descriptors) for the new addition/removal
pairs. At this time the free bytes were 16,168,927,232, reserve
16,106,127,360 and conservative estimated peak 3,587,167,992;
execution was not eligible. The plan performed no new native execution or
laboratory write. Separate temporary test materialization matched all four
new exact source trees (69/34 and 72/34 files), then was cleaned up.

Integrated Cargo-built example SHA-256
`1462b03eec0173a23821dcd057aaf458b2a33e5d0ad5b06751d4b6241bb1a49b`
reproduced all four whole-registry comparisons on the combined source.
Full `cargo test --locked -p ibcmd-restructure-engine` and
`cargo test --locked -p ibcmd-config-apply`, both example builds and
`cargo clippy --locked -p ibcmd-restructure-engine -p ibcmd-config-apply
--all-targets -- -D warnings` passed; external disposable SQL probes were
not executed by these local commands. Physical-adapter guard passed
without baseline changes.
