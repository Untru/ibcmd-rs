# Existing Style membership and optional body publication

The public-fixture File integration test
`file_infobase::existing_file_style_membership_and_optional_body_roundtrip_on_both_profiles`
failed before implementation at the first addition:
`shared S1 admission refused ... staged body has invalid copy framing:
changed existing template has no active body [body-row-unreadable]`.
Independently, the read-only native pair replay refused
`root member Style has no measured leaf registry projection`.

The root projection now distinguishes a typed Style resource from a
descriptor-only leaf, including exact owner/body presence and versions.
It verifies the complete old/new StyleItem type graph, stored descriptor
ASTs, native body framing and closed references. An absent optional body
is different from an unreadable or undeclared physical row. The ordinary
shared planner uses real locked root-leaf facts; Role edits still require
their separate empty security census. SQL Server binds the full snapshot,
including its exact physical part census, and gives its ordinary gate
only confirmed optional-body names and owner kinds. It supersedes the
retained-only selected reader only for that fully bound Style transition.

## Independent native controls

Immutable manifest
`initial-style-first-apply-58e4f9db35/manifest.json`, SHA-256
`d1d44ece2c47168901b469fa9b6d47fc3ca2c6df67357040661ba7402a371deb`.
For each platform, the authored source changes precisely
`Configuration.xml`, `Styles/CovErpParityStyle.xml` and
`Styles/CovErpParityStyle/Ext/Style.xml` between the empty-style and
body-style controls. The independent first-applications have equal
16/17 logical service payloads (only the registry changes) and
71/71 equal non-service table definitions and data. These are separate
initial applications, not a same-stage native publication measurement.

| Profile | Control | Applied rows SHA-256 |
|---|---|---|
| 8.3.27.2214 | Empty Style | `6c761bc268c6ae97603fecc2efd1e0810e0dcc0cd602e32a5228d184ed676a43` |
| 8.3.27.2214 | Populated Style | `774611102d358e5bf25fe42c9a66fdd0e806d67dced62c10e180f3b07e0adf38` |
| 8.5.1.1529 | Empty Style | `08c253e5685c08dd92387561cd2cd7ad6fc32141eea39dd5a320bfac13cf1b8f` |
| 8.5.1.1529 | Populated Style | `8f369a8351acedca9ceeeff82d5437b4fa14f9da44872a7bcecee18d79dfac` |

The `role_registry_first_pair --closed-cohort <profile> <empty-style>
<body-style>` example now succeeds on both exact profiles. Complete
inflated registry equality in both directions, one typed Style addition
and inverse removal, no unrelated root property change. The two
independently generated unrelated module streams per pair remain from
their own preimage; no production normalization is introduced.

## Verification

- The above actual File CLI regression passes on both exact profiles
  with the native tool path absent. It exercises six directed stages per
  profile, including populated descriptor/body addition, retained body
  removal and restoration, complete owner deletion, first/last class
  insertion/removal, exact readback and repeated apply. The non-service
  physical tables and schema remain exact.
- `cargo test --locked -p ibcmd-config-apply --lib
  style_lifecycle_binds_sql_and_shared_postgres_publication`: one passed,
  covering eight transitions per profile. Both SQL plan routes bind the
  same registry; a changed part digest or missing held facts cannot admit
  the transition. The shared output retains the schema, removes/installs
  exactly the proved logical rows and clears the stage.
- `a_multipart_style_body_requires_its_exact_complete_projection`:
  one passed. A wrong-name, wrong-kind or missing projection cannot
  admit the changed multipart body.
- `a_new_style_body_needs_a_closed_typed_item_graph`: one passed
  on both profiles; a new body pointing to an absent declared item
  is refused with the exact typed-body reason.
- The full config-apply (349 library tests plus enabled integration
  suites), restructure-engine (200 library and 204 bootstrap tests
  plus other suites), and Clippy for both crates passed. Strict OpenSpec,
  the unchanged physical-adapter policy and its self-tests also passed.
  Existing opt-in native/live SQL cases
  were not silently enabled or counted as successful execution.
- Complete local `cargo xtask check --keep-going` at this Style
  checkpoint: 37 steps passed. The exact evidence commit
  `43e838462c5b3a87b6b9869d9c228239e9a940ed` passed all seven
  GitHub checks (three expected workflow skips).
- The compact Style replay driver read-only preflight validated eight
  source cases on the immutable controls.

## Sealed own File replay

Built from the clean implementation commit
`e80d069f3cc291d4a592c97e2582e84cfbfecd71` with
`cargo build --locked --profile iter` and embedded commit/dirty=false.
Binary SHA-256:
`954024e950766a29f0ad7d71ea551473674fe12ad8df0672765adb200424c8a1`;
independent physical reader:
`5a6d6a70ceba2795ebef3fad7e6f259a56a043d409e5cf7acf91d822e829baea`.
Executed `tools/replay-existing-registry-leaves.py --matrix styles
--controls <immutable controls> --execute` with the explicit binary
and reader SHA-256 arguments and the F-volume lab root. No native
tool is on the candidate PATH. Each case uses a single disposable
approximately 4 MB source database, the canonical export and the
controlled overlay; the frozen inputs remain unchanged.

Receipt `own-styles-registry-matrix-dc787ed07d3647b2808871356ce39995/manifest.json`,
SHA-256 `ee650cf8890fa61a9f6c5ab6a93cb845dde32731466b1d8a174c6720acd6e47c`.
All 96 commands executed successfully, and all eight forward/reverse
source trees were byte-identical to their intended canonical trees
(apart from separately generated ConfigDumpInfo). All eight preserved
the exact non-service schema/data, had empty stages, and repeated
forward and reverse apply without changing the file. Complete inflated
reverse registries matched eight of eight; two retained-body cases
also matched compressed bytes. Six membership/first-last-class cases
differed only in reversible registry compression. The harness retained
the strict compressed-byte criterion and therefore returned exit 1
(2/8 strict, 8/8 logical), rather than disguising the distinction.

Live same-stage native, SQL Server and PostgreSQL execution remains
open; pure planning evidence does not assert physical SQL publication.

The complete #817 acceptance remains open, including combined
unmeasured families, assigned-user Role transitions, runtime relations
and the full backend/profile/format matrix. No parity baseline is changed.
