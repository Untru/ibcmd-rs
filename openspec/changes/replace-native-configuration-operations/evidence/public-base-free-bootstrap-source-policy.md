# Component B2.2: ordinary base-free configuration bootstrap

The production candidate is `1ff05c311b2a7880c712c887d2990bf39e22c4a4`,
from integrated base `8f31cb87cd4c1812cb3d3736257499600416cbfe`.
Rust 1.95.0, Windows x86_64, portable build.

The existing `cf bootstrap --base-free --platform` command now explicitly
passes Source and the root cancellation callback into the real stage
compiler. It keeps canonical descriptor and body dispatch, semantic refusals,
service inventory, body layout, sorted storage keys and Format15 publication.
Checked regular-file reads and compiler adapters carry Source through raw,
prepacked and module intake. Resource refusals propagate through per-object
failure collection; existing semantic fallbacks may not consume a typed
resource abort. Collected rows move into the patch, with fallible membership and
order storage and the prior first conflicting duplicate diagnostic.

The measured scalar TextDocument uses the existing low-level raw DEFLATE
encoder under Source, and exact complete streamed inverse verification. The
previous compressor and bounded defaults remain; it is not a new native
layout. Public publication reuses B2.1's checked complete CF writer/reopen and
no-clobber commit. The explicit oracle research build and other stage
consumers retain compatibility policy. No dependency, native executable,
live infobase or alternate compiler was introduced.

## Actual CLI RED then GREEN

Permanent test:

```text
cargo test --locked -p ibcmd-rs --test integration --no-default-features cf_bootstrap_package_intent::base_free_configuration_bootstrap_accepts_complete_high_ratio_source -- --exact --nocapture
```

The complete generated Configuration carries valid CommonModule and
CommonTemplate (TextDocument) descriptors. A tiny module and text succeed
first. A complete BOM-prefixed UTF-8 comments-only BSL of 2,430,003 bytes
succeeds even before the implementation: inner V8 page framing lowers the
outer compression ratio. Test-only checkpoint `18b2c757` disproved that
initial ratio hypothesis; the proper permanent witness is text from the
actual native raw `Ext/Template.txt` route, equally 2,430,003 bytes.

Generated-source SHA-256:

| Source | SHA-256 |
|---|---|
| BSL | `58a4cfaca38f2c6a018ef54c2aa4c879849502ee52d5d5cdb853ac985394041f` |
| TextDocument | `ff2c53356e77f9072a2b7768e8188fd22e220c883d0af9c9cb06572c164ce170` |

On test-only `5b7d0d7d1251d4703b669ff5b1fcf7d131ca320f` (RED exit
101), both preceding controls succeed, then the complete ordinary tree
fails at the raw text codec's real inverse: `base_free_compile_failed`,
`decoded payload ratio 491520/2377 exceeds the configured maximum 200:1`.
No fixture metadata is malformed and no default was altered to manufacture
the rejection.

On the candidate, both 8.3.27.2214 / 2.20 and 8.5.1.1529 / 2.21 succeed.
The test independently reopens all eight CF record identities and verifies
complete decoded raw text bytes and the complete inner V8 module text bytes
and digest. The explicit bounded decoder still rejects the measured high
ratio; an existing destination and a late malformed descriptor refuse
without changing the previous CF or source, without a new output or
temporary publication residue. PATH is empty, no memory override is supplied,
and a Drop guard deletes generated fixtures. The final portable executable
SHA-256 was `802d04efd3af10905f6e2f8cb67194c7f549340d543a45c0bd0efc1bb5c10d66`.

## Verification at exact candidate

| Command/scope | Result |
|---|---|
| Root integration `cf_bootstrap_package_intent:: -- --test-threads=1` | 17 passed, 0 failed (27.17 s) |
| `cargo test --locked -p ibcmd-cf --lib` | 37 passed |
| Root filtered `mssql::base_free_cf::source_patch_tests` | 2 passed |
| Root filtered `mssql::stage_resources::tests` | 1 passed |
| Root filtered `mssql::original_source_tests` | 4 passed |
| `cargo clippy --locked -p ibcmd-cf -p ibcmd-core -p ibcmd-xml -p ibcmd-compiler --all-targets -- -D warnings` | passed |
| `cargo clippy --locked -p ibcmd-compiler-families --lib -- -D warnings` | passed |
| `cargo check --locked -p ibcmd-rs --all-targets --features platform-oracle` | passed |
| Physical-adapter policy guard | passed, unchanged baseline |

The new CF test checks unchanged wire bytes for empty, small, random and
high-ratio input, exact verification and mismatch rollback, and typed
interruption. Stage controls check sorted identical-row deduplication,
first conflict order, typed cancellation/allocator errors through a legacy
fallback and original owned-source compatibility.

Combined changed-crate all-targets Clippy remains unproven in the isolated
worktree: the `ibcmd-compiler-families` test's existing
`assets.rs:1910` `include_bytes!` requires the uninitialized fixture
submodule (`-5c77f42be7cf67ea5dace3d57ed7fff27e42cf00`). Its exact
`corpus-graphical-schema-image/input/bodies/pixel.png` include is present
unchanged on the pre-change test-only checkpoint and the named file is
absent from this checkout. No fixture initialization, test alteration or
gate bypass was performed. The full integrated checkout must run the
unchanged all-targets gate.

Local immutable command-log SHA-256:

| Log scope | SHA-256 |
|---|---|
| Genuine RED | `f76459663fb0142b824932526c56af729e8a33ccfe9a42bd40ad75b8805a715b` |
| Complete package-intent GREEN | `2ba8ea8d86f3c8074633a316a4fff7464f771def41858007779b16fcdf59ce54` |
| CF unit | `334ab007bde447711e7bcd87d999b27df0fef14da4c3b3ea0d60fea2796dc5a4` |
| Stage patch | `67365730f57f2cd587156347aa126452a971d371e16dc8c5150751119a625475` |
| Stage resource handling | `57d3a148686edbfea845746e9cade70de2878b01501bfb33862ea230cdeb2c7a` |
| Original-source compatibility | `886fbc29370a874e125d8cced715c16370ce8fc9e2ea0f7af4851ae67d3edba2` |
| Four-crate lint | `d3649b335b8326d2d99f6f2ce9ac0b6ebf8a048b2aa1c7875340aaa1ff4dcfde` |
| Family library lint | `39a9f9ea88f5091085d3663099c9001483eab627204c51bea714e3e28535acff` |
| Combined lint missing fixture refusal | `bd8f8319e01bab932ff31405d2f85ed248744dc14182ae48198e8a77df8bac67` |
| Oracle all-targets compile | `41e924e2f6e6521c15d42500a1d72692718e3e16acd80fece405580cd595a3a6` |

No oversized (>32 MiB) generated source, native run, or disposable infobase
was required in this resource-constrained component. This confirms B2.2's
actual small high-expansion base-free route, not a measured public >512 MiB
run or universal quota removal. Metadata model/listing/parser allocation,
specialized body encoder semantics, legacy ModuleContainer, live
File/MSSQL/PostgreSQL source import, external/extension, EDT, export and
existing-base paths remain explicit frontiers. The whole B2 contract/task
6d and issue #817 are not closed by this component.

## Independent-review correction: complete typed Source resource forwarding

The independent review of `6aff73d9592a661a1ac6557e32d08da2fd122a60`
found a difference between stage refusal collection and public reporting for
standalone counter failures and checked-source I/O exhaustion. Test-only
checkpoint `68505bc99ca037968f38d3b50c381fbbeb73f1a4` ran
`cargo test --locked -p ibcmd-rs --lib --no-default-features source_resource_cases -- --nocapture`
and genuinely failed both controls (exit 101):

- Stage semantic failure collection lost encoder and decoder counter
  overflow, and the nested `ResourceLimitError::CounterOverflow`.
- Public Source reporting lacked the secondary `resource_exhausted` code
  for standalone storage patch retained-count overflow, both raw codec
  counters, nested resource counter and checked descriptor read
  `SourceTreeError::Io(OutOfMemory)`.

Corrected production `2cc2e9aa62bff83c59f9db9cd53d6c517b75894b`
uses one narrow type-aware error-chain classifier in the stage and public
Source diagnostic boundary. Checked file input, row DEFLATE and per-body
fallbacks map only actual I/O OutOfMemory to the existing typed allocation
failure. Existing typed resource errors retain their original cause; genuine
semantic refusals and compatibility quotas do not become resource errors.
No diagnostic-text heuristic, new quota, dependency, format or body codec.

The same command succeeds (3 passed, 0 failed, including direct descriptor
error normalization). The complete filtered `mssql::stage_resources::tests`
scope succeeds (3 passed, 0 failed; two tests overlap). The controls use
existing synthetic typed error variants and nested error causes; they require
no actual host OOM or extreme input/request sizes. They assert stable public
umbrella errors and unchanged semantic/Bounded messages.

The prior actual two-profile high-ratio CLI integration test is also green
at exact corrected production (1 passed, 0 failed, 2.34 s). Its previous
8-record, exact inner-module and raw-text readback, explicit Bounded refusal,
no-clobber and malformed-descriptor checks are unchanged. The corrected
executable SHA-256 is `774c6c0652b5666ad45a08e98ea276f1483709f011ad4ea1d2f492a78f70d1d5`.
No native execution, larger fixture or live infobase was run. Earlier
component-wide and integrated gates remain required as documented above.

| Exact local command-log scope | SHA-256 |
|---|---|
| RED typed resource cases | `75bd286f301677311f4186cbb963beac40e035458a72ff2506082ba06d8f2da7` |
| GREEN typed resource cases | `3ba1cf11ac05c7bbbcb6adc6f19a0a7d7dda9ad683169691946e2c881aac0265` |
| Stage resource suite | `f45edb21c2fb6ddcd30cfd108b2c297b97cbdb75ff5e31cddd4470d928a67e33` |
| Actual high-ratio CLI | `95a63cc40801090cf82a239389cd868529f5d31be4eaf0b0740834cd3561a22e` |
