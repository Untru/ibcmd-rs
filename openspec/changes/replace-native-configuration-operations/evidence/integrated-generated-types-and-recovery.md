# Initial generated types, direct references and historical recovery

The integration source `fe5b03fd3340937a9ac7e9d676cdd0a951ac64c8` combines
the independently approved direct reference builder and initial generated
type cache planner. The integration keeps both the shared attribute-pattern
lowering seam and the iterative defined-type graph traversal; it retains all
existing physical-adapter baseline records and appends only the reviewed
three classifications for the new generated-type source file.

## Integrated verification

- `cargo test --locked -j1 -p ibcmd-config-apply -p ibcmd-restructure-engine -p ibcmd-restructure --lib`: 514 passed, 14 ignored, 0 failed.
  Log SHA-256 `8614eb2cb77407b7aeabb7563e3548329574615932ea8398dafd5ede0d765c74`.
- `cargo test --locked -j1 -p ibcmd-restructure-engine --test bootstrap`: 69 passed, 0 failed.
  Log SHA-256 `0b455233782b6ebd434f165ca7e1467f21a8682f1757c717c87d89e79e8f8d2e`.
- Physical-adapter policy, format and pinned strict OpenSpec passed.
- Independent integration review: APPROVE. The review confirmed the exact
  union of both parents' policy records, requirements and unconflicted files,
  and the absence of broadened direct-reference admission. Review SHA-256
  `d66ce07174ac6e63dc5d5d0f3392586c338942629bb3824156d1f7996a144637`.
- Independent generated-type review on `0de3bdc82f48d19ab88c8d24c71fe413ebe851bc`:
  APPROVE; separately reran the sealed reference comparison, 14 valid stages,
  224 exact SI comparisons and one expected malformed native-count refusal.
  Review SHA-256 `423ffc4628409f28fe03d9e14a172e53ca163b5f47057834448aaae3d9feabd3`.

## PostgreSQL historical recovery compatibility

The explicitly ignored read-only opt-in test
`postgres_apply::recovery::tests::read_only_historical_recovery_artifact_validation`
was run on 58 complete retained first-application artifacts. It opened and
validated the original manifests, postimages, row packs and typed first-plan
proofs; it did **not** connect to a database or execute restoration. Before
and after each test the original manifest, postimage and row pack hashes
were checked; all 58 remained unchanged.

| Format / source compatibility | Accepted | Refused |
| --- | ---: | ---: |
| Legacy first v1 / 8.3.27 | 17 | 3 |
| Legacy first v1 / 8.5.1 | 19 | 1 |
| Profile-bound publication v2 / 8.3.27 | 10 | 0 |
| Profile-bound publication v2 / 8.5.1 | 8 | 0 |
| **Total** | **54** | **4** |

All four refusals have the same pre-existing inconsistency: the manifest
records lowercase physical names but its postimage records mixed-case
names. They are old pre-fix artifacts, not new refusals of the typed initial
record proof. The original implementation before the empty structural
publication commit already required exact name equality, and the retained
original red log reports the created-table inventory mismatch. The later
final legacy CLI artifacts for both profiles and all other consistent
artifacts pass. No identifier alias or case-insensitive recovery exception
has been introduced, and the original refused artifacts are preserved.

- Immutable selected-artifact census SHA-256:
  `dcc0a9cb8a378137f101bd01e9ad07a8915f531497ad83f23c802e79c925dfda`.
- Report SHA-256:
  `5b4be042ef55338ff7bdcf990606b514e74a375539a1e8ace9a8ebc01a9e70f7`.

This is an integrated unit/bootstrap and read-only compatibility checkpoint,
not a full native-free backend lifecycle or complete Coverage/BSP/ERP proof.
