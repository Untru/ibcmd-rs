# B2.4 component evidence: complete CF read and repack

Issue #817. Code commit `85552752a325c2139635d36437e4553ee125291c`.
This component extends the already reviewed Source operation policy through
the complete `ibcmd-cf` archive decoder, neutral owned `StorageImage`, repack
projection, writer, reopened validation and atomic publication APIs. No root
CLI, compiler, overlay, native runtime, dependency or mandatory gate is changed
in this component. Existing bounded APIs select the same bounded behavior.

## Failure-first and positive synthetic controls

The generated clean-room Format15 and Format16 archives contain a complete
2,548,000-byte (2.43 MiB) logical body encoded as a 2,486-byte raw DEFLATE stream,
with an actual nonzero opaque raw element header, format-native physical address
records, retained layout metadata and an absent-data record. Before the fix, the
new Source API still delegated to the bounded decoder and the focused test
failed with:

```text
Payload { index: 0, name: "body", source: Limit(CompressionRatioExceeded
{ maximum: 200, encoded: 2486, decoded: 507904 }) }
```

Both revisions now decode through the explicit Source path while the bounded
default still refuses this legitimate high-expansion input. With an intentionally
tiny bounded budget (`ResourceLimits::new(1,1,1,1,1)`), Source retains original
entry ordering, actual logical header bytes, source TOC address attributes,
present/absent state, packed and full decoded bytes, source provenance and
revision-specific preamble. Repacking preserves exact live records while
relocating physical addresses according to the existing deterministic writer;
deleted/free storage addresses are not falsely claimed byte-identical.

The writer validates every packed stream against the complete retained plaintext
with `verify_exact_with_check`, avoiding another full decoded allocation. The
same Source policy applies to the reopened artifact; exact names, raw headers,
packed bytes, decoded semantics and absent state are independently checked.
Checked IO adapters propagate the typed callback failure through lower-level
Read/Seek/Write APIs at chunk boundaries; actual addressability, allocation and
wire-format validation still constrain source operations. Bounded constructors,
fixed resource policies and untrusted deserialization are unchanged.

## Fail-closed and publication controls

The synthetic integration test executes all four scenarios on both revisions:

* Source complete image and actual raw physical attribute preservation; bounded
  high-ratio refusal remains.
* Deterministic repeated repack and exact reopen. Changed opaque header, corrupt
  raw DEFLATE (truncated and trailing bytes), truncated output and mismatched
  neutral plaintext refuse. Invalid expected image fails before any writer bytes.
* Cooperative typed cancellation at early, middle and final checkpoints, including
  the last prepublication check; no destination or `.tmp` artifact survives a
  cancelled atomic publication. Existing destination bytes remain unchanged; a
  simulated concurrent creator immediately before the final hard link wins and
  is not overwritten. Bounded publication of the high-ratio image also refuses
  without residue.
* Present empty data is distinct from absent data; only present records invoke
  the explicit encoding classifier. Both states are independently reopened.

No native process or laboratory infobase was needed. Synthetic temporary
publication directories use test-owned cleanup guards, and no new F laboratory
data was written. This is a component proof of the generic archive route, not a
claim of complete CF configuration import, overlay, actual native platform parity
or the root Source CLI integration.

## Verification

* Failing-first:
  `cargo test --locked -p ibcmd-cf --test source_repack complete_source_archive_retains_both_native_revisions_and_absent_state -- --nocapture` — failed for the exact bounded ratio above before implementation.
* `cargo test --locked -p ibcmd-cf --test source_repack -- --nocapture` — 4 passed.
* `cargo test --locked -p ibcmd-cf` — 37 unit, 1 free-page integration, 4
  Source integration tests passed (42 total; zero failures).
* `cargo clippy --locked -p ibcmd-cf --all-targets -- -D warnings` — passed.
* `cargo fmt -p ibcmd-cf`, `git diff --check` — passed.
* `cargo xtask affected` — root branch spans 804 files vs its merge base and
  reports the entire cross-crate gate; the isolated component covered its exact
  crate. The combined root owner must run the broader integrated checks, not
  treat this component's tests as the release gate.
