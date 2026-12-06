# Bounded portable first-publication integration (#866)

Extraction base: `b36b0ac91969b2c6b9ce4a5a6a2ae71814544b1a`, which
contains the accepted configuration snapshot and guarded typed renderer.
Public fixture pin: `e059932b527bc6e7e3f33916a30c225039076588`. Only the six
relevant generated Catalog/Document descriptors were checked out; no large
configuration, live database or platform executable was used.

The retained source history is `f9db3c58b`, `996b528fd`, `42758b0c2`,
`913f54cca`, `566f0ae2b`, `5a6ddc9df` and the bounded service validation
from `81a9cfd41`. The complete versions-stream correction is based on
`801c439fa`, the strict descriptor reader on `3775a4b5e`, and the declared
Configuration module-group owner on `cde264a35`. The earlier `d092445b7`
policy scope is preserved, without bringing in File/PostgreSQL executors or
additional metadata families. Historical reference hashes and their
provenance are in [bootstrap-service-caches](bootstrap-service-caches.md).

## Failing-first and completed verification

`cargo test --locked --offline -p ibcmd-config-apply --test first_publication`
on the extraction base with the new test failed with `E0432` (unresolved
`ibcmd_config_apply::portable` and `restructure::bootstrap`). This is the
missing-capability red, not a claim that a pre-existing route mispublished.

The completed bounded candidate passed:

| Command (all `--locked --offline`) | Result |
|---|---|
| `cargo test -p ibcmd-restructure-engine -p ibcmd-config-apply --test bootstrap --test first_publication --test snapshot` | 26 bootstrap, 4 publication, 13 snapshot, zero failures |
| `cargo test -p ibcmd-restructure -p ibcmd-restructure-engine -p ibcmd-config-apply --lib` | 53, 164, 210 passed; three previously ignored engine cases; zero failures |
| `cargo test -p ibcmd-metadata-model --lib metadata_model::root` | 8 passed, zero failures |
| `cargo clippy --no-deps -p ibcmd-restructure -p ibcmd-restructure-engine -p ibcmd-config-apply -p ibcmd-metadata-model --lib -- -D warnings` | pass |
| `npx --yes @fission-ai/openspec@1.6.0 validate replace-native-configuration-operations --strict --no-interactive` | valid |
| `tools/validate-physical-adapter-policy.ps1` and `-SelfTest` | both passed |
| `cargo fmt --all --check`; `git diff --cached --check` | both passed |
| `cargo xtask affected --base b36b0ac91969b2c6b9ce4a5a6a2ae71814544b1a` | pass; reports the five affected crates and required root/CI gates |

The planner tests compile a synthetic complete stage in memory, and bind all
four rowsets and both schema copies through the existing fingerprint. Both
profile fixtures exercise all three timestamp backends. The engine checks
sixteen complete derived SI bodies against the independent historical hashes,
the initial cache version inventory, MobileVersions.dat, exact typed schema
entries, XDTO and allocation counter. The added mixed-object cases use the
tracked initially empty core DBNames and DBSchema models: every core entry
is preserved, two Catalogs plus one Document allocate precisely three
physical tables and six names/reservations. The `PublicationPlan` test binds
the created tables, final schema and allocation ledger to the same output.

The pure refusal and preservation tests cover signed/unclassified envelopes,
malformed or trailing streams, invalid versions counts, owners and UUID
aliases, invalid/generated duplicate name ledger, orphan extension-version
state, non-main schema, stale snapshots, wrong clocks
and unrelated service rows. Framed declared module bytes are preserved, not
rewritten or interpreted as source. No license, credentials, rights or
instance identity is generated, copied from a reference or modified. The
executor must still bind actual additional physical/extension state; this
pure output does not authorize a physical publication.

The policy gate's base inventory of 338 files and 12,351 occurrences remains
intact. Only four new production files and five one-count historically
reviewed protocol/serializer occurrences are added, detailed in
[bootstrap-policy-inventory](bootstrap-policy-inventory.md).

The broader touched-library Clippy attempt fails at the two existing
`clippy::nonminimal_bool` diagnostics in the unchanged base file
`ibcmd-xml/src/source_defaults/structural_forms.rs:365,368`. The isolated
#865 base run and #862 merge gate reproduced those diagnostics on exact
base code; base and candidate blob are both
`bba09592bd8d69c076c1c71d4e75cd633dc4c10f`. The scoped no-dependencies
Clippy check above passed. This increment does not silence or change the
unrelated file or replace the full merge gate with the scoped check.

## Scope of acceptance

The bounded pure planning increment is implemented and testable without a
database backend. It admits only ordinary Language, CommonModule and simple
Catalog/Document families with complete declared inventory. File/PG locked
snapshot readers, physical executors, recovery, CLI routes, extended family
bootstrap, platform-specific housekeeping and complete #817 acceptance
remain separate. The historical 8.5 reference includes 8.5.1.1150; the
8.5.1.1529 generated descriptors are covered here by the pure profile plan,
not a fresh platform or live backend result. Full required CI and independent
review remain the merge gate.

## Scratch custody and cleanup

All tests used uniquely owned temporary namespaces and a single owned build
target with two build jobs, reused only by the imminent next verification
step. There were no live database or platform-process resources. The scratch
namespaces `tmp-red`, `tmp-green`, `tmp-regression`, `tmp-final-integration`,
`tmp-final-units`, `tmp-metadata-root`, `tmp-clippy`, `tmp-policy`,
`tmp-core-replay`, `tmp-clippy-no-deps` and `tmp-affected` were individually
checked empty and removed; verified absent after their runs. The successful
strict OpenSpec run left a Node compile cache in its owned `tmp-spec`
namespace (572 files, 1,472,592 bytes); exact-path removal was rejected by
the execution policy, so it is recorded as blocked, not silently retained or
bypassed. No active owner process or reparse point was found there.

After the affected report, the entire owned target (17,167 files,
5,364,817,356 measured file bytes) was cleaned using `cargo clean` and the
path was verified absent. Host free-space readings immediately before and
after that cleanup (bytes):

| Drive | Before | After |
|---|---:|---:|
| C: | 34,817,548,288 | 34,817,478,656 |
| E: | 306,503,753,728 | 306,503,753,728 |
| F: | 252,643,766,272 | 257,578,070,016 |

The host has concurrent work; free-space deltas are observed values rather
than attribution to one process. Compact committed source/spec/test evidence
is preserved, and no ephemeral database, source export or compilation cache
is committed.

## Independent review corrections (#869)

Base `2d84f5953db083a4465c29f397e0bcbe362fc026`. Three pure failing-first
tests on the preceding implementation reproduced the two findings:

- `cargo test --locked --offline -p ibcmd-restructure-engine --test bootstrap requires_complete_serialized_delimiters -- --nocapture`:
  0 passed, 2 failed, both with the expected erroneous admission of incomplete
  DBNames/DBSchema serialization delimiters.
- `cargo test --locked --offline -p ibcmd-restructure-engine --test bootstrap initial_qualified_metadata_names_are_case_insensitively_unique -- --nocapture`:
  0 passed, 1 failed on erroneous admission of a same-family case variant.

The shared semantic readers now expose strict opt-in entry points, each
using the existing complete brace grammar once. Only the first-publication
caller selects them. The ordinary read-only `parse` and `parse_row` behavior
stays unchanged. Missing, repeated and trailing delimiters are rejected,
while both previously measured complete core models remain valid. A set of
qualified metadata names uses the same Unicode lower-case comparison as the
existing metadata declaration validators. Same-family spelling variants
are refused; a Catalog and Document may retain the same unqualified name.

Final tests (all `--locked --offline`):

| Command | Result |
|---|---|
| `cargo test -p ibcmd-restructure-engine --test bootstrap` | 29 passed |
| `cargo test -p ibcmd-restructure --lib` | 55 passed |
| `cargo test -p ibcmd-config-apply --test first_publication` | 4 passed |
| Physical-adapter policy guard, existing baseline | passed, baseline unchanged |
| OpenSpec strict validation | valid |

All new tests are pure in-memory grammar/model checks. No live database,
platform process, new fixture or protected state operation was used. All
six owned review scratch namespaces (`tmp-red`, `tmp-name-red`, `tmp-green`,
`tmp-units`, `tmp-portable`, `tmp-gates`) were checked empty and removed;
the unique review target (9,103 files, 2,722,973,137 measured file bytes) was
cleaned and verified absent. Free space immediately before/after target
cleanup in bytes: C: 34,786,938,880 / 34,786,869,248;
E: 306,504,126,464 / 306,504,069,120;
F: 252,625,793,024 / 255,140,110,336. No new blocked residue was created.
