# Guarded CF/CFE publication commit integrity — 2026-12-07

The ordinary CF/CFE shared archive writer previously validated the reopened
archive *before* the caller's source/report prepublication callback. The
separate physical identity check afterwards did not prove that its bytes
remained those of the verified package, or that cancellation requested in
that callback had been observed.

The writer now hashes the exact bounded byte stream around its existing
semantic archive readback. After the callback it revalidates complete
length/digest/regular file identity and checks cancellation immediately
before the exclusive link. It holds the read handle through commitment
(Windows denies write/delete sharing; the regular Unix temporary is created
with owner-only permissions). It then independently checks the actual
published path and bytes without cancellation, because the link has committed.
An unverified committed output is explicitly reported and preserved, as is
its retained temporary name. Writer/read handles close before guarded cleanup
on error and unwind. A cleanup refusal is reported with its actual path;
late cleanup failure remains separate from a prepublication refusal. Existing
no-clobber and semantic archive validation are not weakened. No dependency
was added: `ibcmd-core::storage::Sha256Digest` hashes a bounded exact reader
with cooperative checks and typed caller I/O mapping.

## Failing-first and focused verification

Base production: merge `946f5db755ae85aaad9ef53bd3143b0d166b7328`
(`fa6d0eceb3e48e5dca6cb31a15df6f80f1c21187` and
`c5348134fc3b59d57867a032317161ee8275a044`).
Test-only RED on the old common implementation:

```text
cargo test --locked --offline --profile iter -p ibcmd-cf --lib guarded_bootstrap_refuses -- --test-threads=1
```

Both ordinary owned-file fault checks returned a successful publication
instead of refusal (2 failed / 0 passed, exit 101). The corrected tests
prove refusal and zero residual files for both Format15 and Format16.

| GREEN command | Result |
|---|---:|
| `cargo test --locked --offline --profile iter -p ibcmd-core --lib exact_reader_digest_binds_length_bytes_and_cancellation -- --test-threads=1` | 1/1 (exact stream, short, extra, cancellation) |
| `cargo test --locked --offline --profile iter -p ibcmd-cf --lib -- --test-threads=1` | 40/40, including both review failures, both revisions, existing no-clobber, blocked and interrupted write tests |

The existing root CFE custody test now injects its one-shot failures at the
actual callback/cleanup phase instead of an ordinal count of identity checks;
this preserves both expected outcomes while allowing the new complete
readbacks. Root verification and full CI follow on the integrated candidate.

Rust 1.95.0, unique owned worktree/target/scratch on F. No native or database
access. Both RED and GREEN cycles had zero temporary-root entries at finish.
The build target is retained only for the immediately following CFE route
verification, then cleaned.

| Cycle | C free bytes before → after | E before → after | F before → after |
|---|---:|---:|---:|
| RED crate | 32504184832 → 32509886464 | 270548168704 → 270547906560 | 252213288960 → 252207030272 |
| GREEN core & CF | 32516763648 → 32075702272 | 270547279872 → 270546731008 | 252091252736 → 252075237376 |

The measured free-space changes also include independent concurrent agents.
