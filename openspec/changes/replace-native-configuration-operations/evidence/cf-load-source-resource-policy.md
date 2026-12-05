# CF load: explicit Source intake, component B1

This component removes compatibility byte/count/depth/ratio quotas from normal
`infobase config load <file.cf>` intake. It does not complete public XML intake,
CF output, all Source allocation handling, extension activation or issue #817.

## Implementation boundary

`ResourceBudget::with_policy` retains checked actual counters under Source;
`new` and explicit Bounded policy retain their previous quotas and diagnostics.
The additive V8 checked Source reader uses actual file extents and the existing
container parser. Marker, range, chain, overlap, sentinel, name and EOF rules
remain unchanged. Per-chain membership uses a checked-reserved HashSet only
for membership; its iteration cannot alter page or diagnostic ordering.

The additive packed-CF decoder preserves physical order, names, metadata and
packed bytes. It uses checked reservation for the record/name inventories and
owned packed payloads. The shared payload inflater can either collect decoded
bytes or verify with a discard visitor. Normal CF load uses the visitor: it
verifies every complete raw DEFLATE stream before publishing stage rows without
retaining a second decoded archive. It rejects trailing input and truncation,
checks cancellation throughout, and commits accounting only on success.

`src/mssql/cf_load_stage.rs` explicitly selects Source; it does not infer policy
from a profile or payload. Its direct normal callers are the offline
`mssql-load-config --script-only`, SQL `load_into_database` and File
`file_infobase::plan_cf_stage` paths. `cf_load_rows` still validates an archived
`deleted` before replacing it with the target's deletion list. Publication and
transactions are unchanged. Error chains retain typed resource/interruption
causes and normal cancellation retains the existing caller cancellation type.

## Genuine failing-first measurements

Checkpoint `548f65d2c` contains the tests and thin policy seams delegating to
the old bounded logic. Core Source accounting fails with depth 3 above the
declared compatibility depth 2; a valid two-entry V8 container fails above
declared compatibility count 1; complete highly compressible DEFLATE fails
with the old ratio 200:1. These are quota refusals, not absent methods or
invalid native data.

The public regression starts with the retained clean-room `tiny.cf`, proves a
small module control, and generates BOM-prefixed UTF-8 comments in the existing
native plain CommonModule body layout. That layout already has retained
[native evidence](../../../../docs/evidence/plain-text-module-body-lead-20260825.md)
and module-blob tests. No alternate container encoding was invented.

The complete module is 2,430,003 bytes. Both actual File CLI load and an actual
owned SQL Server infobase reject the same input on the old 200:1 quota. The
input CF SHA256 is
`d7d61f9683731dd06610986a820422be6a96e8324d42a4b5fa8dcbcab9937409`.
The retained old executable SHA256 is
`287762f8d043fb97b443a2e9649d02779ba3b9cf4ab8f07a97d36f4ee2648ac0`.

Earlier fixture preparation/compile failures and an incorrect directory
snapshot assertion are retained in the local receipts and excluded from
functional RED/GREEN counts.

## Completed checks

| Command/check | Result |
| --- | --- |
| `cargo test --locked -j1 -p ibcmd-core -p ibcmd-v8 -p ibcmd-cf --lib` | 240 + 37 + 33 passed |
| `cargo clippy --locked -j1 -p ibcmd-core -p ibcmd-v8 -p ibcmd-cf --all-targets -- -D warnings` | passed |
| `cargo test --locked -j1 -p ibcmd-rs --lib --no-default-features mssql::cf_load_stage::tests::` | 3 passed |
| `cargo test --locked -j1 -p ibcmd-rs --test integration --no-default-features file_infobase::a_complete_high_compression_cf_module_loads_without_platform_tools -- --exact --nocapture` | 1 passed |
| `cargo test --locked -j1 -p ibcmd-rs --test integration --no-default-features file_infobase::a_cf -- --nocapture` | 2 passed |
| Physical adapter policy guard | passed; baseline unchanged |
| OpenSpec pinned strict validation | passed |

Source reader tests preserve both format-15 and format-16 projections and
exact duplicate/corrupt-container refusals. Callback tests cover initial,
mid-stream and final cancellation with typed causes. Payload tests cover
high compression, complete-stream/trailing/truncated input, atomic counters
and cancellation. Explicit Bounded controls still reject their chosen quotas.

The File regression runs the actual CLI with an empty PATH, independently
reads every staged packed row and decodes the exact module. Two late-invalid
`versions` streams (truncated and trailing) are refused after the large module;
live 1CD, prior backup, valid source and invalid source remain byte-exact.

The actual SQL target is an owned disposable database populated by the tool's
real `infobase create`, not a mocked client or substituted schema. With an
empty candidate PATH, public CF load succeeds. Independent SQL readback
matches all seven packed source rows, sizes and part numbers; the stage has
eight rows including its target-specific `deleted`. Independent decompression
matches all 2,430,003 module bytes, SHA256
`36f14714604673111ed51b5a318bf6c7931732536d18dcbc6bdd0770bdc6ad49`.
Both late-invalid inputs fail with exact stage/header/source preservation;
published Config remains unchanged. Ownership, physical paths and absence of
sessions are checked before dropping this database; readback confirms removal.
This is a CF intake/publication measurement, not native schema-apply parity.

The final measured executable SHA256 is
`9cb5f73b2f64d1f672c96e61a8a6e17450e80a7d579e54a45b075cbe9b1c5894`.
This component's frozen A base has no `build-info` command. Binary provenance
therefore uses exact Cargo/source and executable-hash receipts, not an assumed
embedded commit. Later source commits after `1e45f9759` change test assertions
and evidence only; production files are identical.

## Remaining acceptance

The canonical V8 ClaimIndex BTreeMap, existing header/name/metadata allocations,
and downstream backend stage/bulk inventories remain allocation frontiers.
Task 6e requires an efficient
fallible ordered index preserving first-conflict diagnostics; this component
does not substitute a quadratic index or promise complete allocation safety.

B2 remains open: public XML/source-tree intake and reconstruction, compiler
caller selection, CF bootstrap/overlay/materialization/output/readback, authored
external intake and EDT source conversion. Semantic model/body/asset/DCS/form
quotas and the legacy ModuleContainer importer remain separately classified
work. No wire/schema/profile/suffix semantics have been relaxed.

`cargo xtask affected --base c1c064a70` also requests the complete File suite
and final `cargo xtask ci`. Full integrated gates and fresh independent review
are required before integration; they are not claimed by these bounded checks.

### Integrated route and independent review

The independent review of `d5717f056` reran all 310 portable tests and
verified the actual File/MSSQL evidence and unchanged policy baseline.
PostgreSQL's public CF load also calls the shared `plan_cf_stage` route under
its existing transaction and locks. The new source intake runs before stage
publication there as well; no PostgreSQL wire/schema or transaction behavior
changed. Its live positive and refusal matrix is still required and is not
covered by the measured File/MSSQL receipt. The integrated CLI and required
CI checks remain separate acceptance gates.
