# Complete physical namespace census — #840

Base: `df2f4d2498c9b0f03edc3eac3086f5353887c4f5`. This is a prerequisite
for initial structural publication, not first registry publication.

## Reproduction and implementation

The existing allocator advances from the greatest captured header, but the
first namespace adapter previously passed only header values of other ledgers.
With synthetic data, a header of 80 hiding a retained entry numbered 110
allowed allocation at 81; an existing identity in another ledger also went
unnoticed. A reservation-only/empty request did not establish a namespace.

Test-first, the unchanged allocation behavior behind the new API produced
1 passing and 3 failing focused tests (the positive control passed):

`cargo test --locked --offline -p ibcmd-restructure --lib extension::tests::fresh_namespace`

`allocate_new_extension_names` now admits the complete main, system and other
ledger mappings before reusing the existing shared counter/reservation
algorithm. It rejects an underreported header, historical owned-identity
reuse (case-insensitive, any kind), nil identity and an empty allocation.
Multiple kinds of the same *new* identity retain the existing allocation rule.
All input mappings are preserved.

The real consumer is `plan_with_main_context` in
`src/mssql_extension_restructure.rs` when the target's DBNames and version rows
are both absent. It reads each captured names row through the existing
single-part, exact-size `param` contract, rejects ambiguous census names,
and requires main and system rows.
Existing namespaces continue using the previous allocation path. The existing
exact-8.3.27-storage admission, registered code-only active metadata proof,
idle-generation checks and guarded paired insertion are unchanged. DBNames
preimages remain covered by the existing guarded SQL phase. No new SQL writer,
registry insert, profile admission or external process is introduced.

## Retained #821 dependency audit

| Historical change (not an ancestor of this base) | Reusable contract and limit |
| --- | --- |
| `4753ad79c`, `4a5ae2cf1`, `7a14ca718` | Authored descriptor/CAS graph closure, complete admission and CAS digest binding. The current `FirstInstallPackage` already validates complete graph and outer root identity; compare the graph adapter contracts before importing broader changes. Not registry/service publication. |
| `50ea53aa1` | Contextual source compilation for a verified modern CFE. Compare its base-binding contract to current strict source proof. |
| `3efeaa486`, `430f97558` | Complete staging preimage for already registered peers, including exact captured epochs and backend visibility. Reuse invariant checks, never substitute a fabricated preimage for an initial registry row. Activation is a separate lifecycle step. |
| `8b12ccd30` | First **main configuration** publication checks complete File extension state; not a first extension install. |

At historical `ea139c415`, evidence `extension-lifecycle-oracle-plan-20261203.md`
is explicitly prepared, not executed. The retained
`native-extension-create-descriptors-20261203.md` confirms the typed descriptor
matrix without direct unsigned active publication. The retained
`task7-connected-extension-stage-20261205.md` describes existing registered
File stage controls and states initial registration is open;
`own-mssql-extension-bundle-harness-20261205.md` explicitly does not claim
a native registry epoch from its synthetic preimage. The later #840 transient
applicability results do not establish the missing persistent lifecycle.

The next admissible publication increment needs independently verified
persistent first install of the own package on each exact build, with complete
ordinary registry and service pre/postimages, immutable unrelated rows, exact
profile admission, application-data controls and atomic rollback evidence.
The absent lifecycle cannot be reconstructed by copying or inventing opaque
material, reusing a registry epoch, or treating staged/diagnostic success as
publication permission. `FirstInstallCandidate::require_publication` remains
a refusal.

## Verification scope

- Pure crate suite: `cargo test --locked --offline -p ibcmd-restructure --lib`,
  35 passed (including four new tests).
- `cargo test --locked --offline -p ibcmd-rs --lib mssql_extension_restructure::tests::first_extension_namespace --no-default-features`,
  4 passed. The extended module suite
  (`mssql_extension_restructure::tests::`, excluding
  `final_admission_structural_plan_preserves_retained_tableless_identity`
  because it needs the separate fixture checkout) passed 30 tests, zero
  failures. It includes the existing exact-profile refusal checks.
- `cargo clippy --locked --offline -p ibcmd-restructure --all-targets -- -D warnings`,
  passed.
- No database, native binary, live credential or trust setting was used.
  This increment adds no write support on 8.5.1.1150 or 8.5.1.1529. File
  and PostgreSQL are not changed; neither consumes this MSSQL names adapter.
