# Task 6e: fallible ordered V8 claims — component receipt

Measured implementation: `feeb4374c0a8c43a154d8659685f1aa15814e4c1`.
Base: `b191d4397da0ad373bf175087467018049cb86e3`. Rust 1.95.0,
`x86_64-pc-windows-msvc`. No dependency or platform-tool change.

## Contract and RED/GREEN evidence

The ordered claim index uses an append-only AVL arena. It calls `try_reserve(1)`
before each append; roots, links, heights and claim ordinals are unchanged if
that reservation fails. Stable one-based handles preserve insertion order
across rotations. A range search prunes disjoint subtrees, visits `O(log n + k)`
nodes for `k` intersections and returns the smallest intersecting handle.
Insertion and a disjoint search are `O(log n)`, including fragmentation.

* RED: `3cc6260fedda0a40454dcd6c0ddbc320e252f07c`, test/design-only change,
  `cargo test --locked -p ibcmd-v8 reader::tests::claim_index_reservation_failure_preserves_claims`
  exited 101 (`E0599`: `ClaimIndex::with_initial` returned a plain index, not
  a fallible result). This is a structural RED for the missing recoverable
  allocation path; it is not an attempted physical process OOM.
* GREEN: `cargo test --locked -p ibcmd-v8 -- --nocapture` passed 40 unit
  tests and five free-page integration tests. The injected reservation
  failure uses capacity overflow from `try_reserve(usize::MAX)` (an actual
  `TryReserveError`, deterministic and requiring no memory stress) before
  each attempted claim, including an empty arena. The typed failure and
  exact old roots, nodes, diagnostics and the ability to continue are checked.
* An independent insertion-order linear oracle checks all positive candidate
  ranges over the small permuted sequence. Another test inserts 65,536 claims
  each in ascending, descending and non-monotonic permuted order; verifies
  reachability, ordering, every stored height and the AVL balance invariant;
  then checks every correct owner and adjacent gap, and the earliest claim for
  a candidate covering all claims.
* Both Bounded and Source readers produce identical full indexes and exact
  generated payload bytes for 8,192 physically permuted data pages, plus TOC
  and name pages, in each of Format15 and Format16. Existing tests cover
  free/live alias, cycles, invalid markers, out-of-bounds and overflow,
  sparse reads, both revisions and deterministic writer roundtrips.
* `cargo clippy --locked -p ibcmd-v8 --all-targets -- -D warnings` passed.

## Fragmented-page measurement

The evidence-only control `4b71503c854f65f00adfd15444aae243e8f939a0`
retains the historical production BTreeMap implementation from the base.
Only the test and design differ from the base. Its fragmented-container test
body is text-identical to the candidate. Both binaries were built with the
same pinned toolchain and unoptimized, no-debug-info test profile
(`CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_PROFILE_TEST_DEBUG=0`,
`CARGO_INCREMENTAL=0`, `CARGO_BUILD_JOBS=2`). Build command for each:

```text
cargo test --locked -p ibcmd-v8 reader::tests::fragmented_containers_preserve_index_and_payload_under_both_policies -- --exact --nocapture
```

Run those two test executables directly nine times each, alternating which
one runs first per repetition. All 18 tests passed, including full index and
payload assertions. The measured duration is opening/indexing the generated
in-memory container, not fixture generation, payload readback or compilation.

| Revision / policy | Historical median, ms | Candidate median, ms |
|---|---:|---:|
| Format15 Bounded | 25.03 | 19.16 |
| Format15 Source | 25.70 | 20.01 |
| Format16 Bounded | 26.40 | 20.08 |
| Format16 Source | 27.61 | 21.75 |

Observed reduction in the indexed-opening median: 21–24% for these generated
controls, not a general native/lib/large-configuration throughput promise.
No wall-clock threshold makes the permanent regression test flaky.
The test binaries' SHA-256 hashes were:

* Historical: `7dee649c63ed524cf12d9291034fb8146acb178e8df89e64421697700a2bd6e5`
* Candidate: `3aae37cad7eb2d51188f8abccc2e7f894f0b05579a69400b311b97cdf2ecfb8d`

Local lab command log hashes (SHA-256):

| Log | Hash |
|---|---|
| RED | `e5acc1a73df46c620af4a2093dc68d37b609b396ad19199e27342dd2e487ef87` |
| GREEN | `5f379bbd633cdf454ef83253ccfae526f94710ca3b2a55ba5ef5d97e0a9e62c5` |
| Clippy | `78d9d74bb234992ad273ef002cbe9ef86ac312efd08278238022ee7527ab2547` |
| Interleaved measurement | `949b398d05bc13722ef3257ff0b8dc75f1e069ac1d1b869c680e3cfe96645feb` |

## Scope and remaining gates

This resolves the specific ordered-claim reservation frontier, subject to
independent review and integrated gates. Other V8 allocations (for example,
header/name/metadata and explicitly Bounded membership storage), surrounding
public compiler and backend allocation frontiers and all remaining source
resource tasks are not claimed here. No codec, profile, quota, error-order
decision or native fallback is introduced. The component tests do not replace
`cargo xtask ci` on the integrated change.
