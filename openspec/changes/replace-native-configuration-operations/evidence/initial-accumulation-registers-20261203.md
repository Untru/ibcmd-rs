# Initial accumulation register publication (2026-12-03)

## Scope

This component supports first publication of the independently measured
accumulation-register layouts. It derives the descriptor graph and registry
members, generated types, type set, recorder owner map, names, physical
relations, index declarations, presentations and XDTO types from the complete
staged configuration. It does not delegate application to native ibcmd.
The measured families include:

- balance and turnover registers with or without dimensions;
- dimensions, numeric/Boolean resources, attributes and applicable common
  attributes, including ordinary dimension/property/shared indexes;
- balance totals including dimensions not selected for turnover totals;
  turnover totals only for selected dimensions, independently materialized
  aggregate dictionary/grid/buffer/delta/state and option tables;
- balance totals splitting and the exact deterministic option seed;
- single and polymorphic recorders, multiple documents with overlapping
  register memberships, hash collisions and rehash, and composition with
  information registers and sequences.

Unknown physical consequences stay closed. In particular owned form/module
assets, master dimensions, unmeasured resource patterns, defined type
dependencies of register members, full-text index effects and indexed
totals-splitting combinations are not inferred. This is not the completion
of issue #817 or arbitrary post-creation register restructuring.

Review specifically identified an applicable plain-indexed common
attribute combined with totals splitting as a valid but unmeasured
input shape. The splitting controls have no common attributes and
the plain shared-index controls do not split totals. An independent
two-profile native probe and exact movement/totals/options readback
for this combination are still required. The planner therefore refuses
it before allocating physical relations; common attributes explicitly
excluded from the splitting register do not trigger this guard.
The test-only commit `6de599affe43dd72f856d35fa3bd83fe5e361df4`
failed on the prior accepted plan, then the guard made it pass on both
profiles. The scoped exclusion regression verifies the existing
document index is allocated but no shared field or index is placed on
the splitting register. The final 34 read-only replay reports
(`accumulation-register-replay-v4-*`) are byte-identical to their v3
predecessors; v4 executable SHA-256
`7e71245b20c72fe1a833c25b6cef343ae2b6e840901c8ac3264d5eaec60e8042`.
The previous successful File receipts remain the measured control
evidence; no new File or native database was written for this guard.
The guard follow-up passes all 133 bootstrap tests, clippy
(`ibcmd-restructure-engine --all-targets -D warnings`) and the unchanged
physical-adapter policy gate.

## Native controls and exact receipts

Clean-room controls generated from the pinned public Coverage subset were
imported and applied independently by native ibcmd 8.3.27.2214 and
8.5.1.1529. Their stage and native-applied files, source hashes, logs,
and manifests remain unchanged in the laboratory. The two native
versions rows whose count is inconsistent with their payload were not
normalized or used as successful parity inputs.

| Profile | Native success | Valid exact plan | Actual own File exact | Malformed native versions |
| --- | ---: | ---: | ---: | ---: |
| 8.3.27.2214 | 17 | 17 | 17 | 0 |
| 8.5.1.1529 | 17 | 15 | 15 | 2 |
| Total | 34 | 32 | 32 | 2 |

The 32 valid inputs matched inflated DBNames, native schema text, all
16 service rows per stage, promoted CONFIG and the relation inventory
byte-for-byte. The actual own File execution on disposable copies with
empty PATH matched all 471 newly created table definitions (260
accumulation-register relations), their field/index shapes and record
contents. All four native split option seed rows agreed exactly. Each
attempt retained the original stage's SHA-256, confirmed its backup and
proved a second invocation was a no-op. 512 service-row comparisons in
the own File run matched. No installed-platform process was used by the
own File execution.

The malformed 8.5.1.1529 staged versions rows were independently
read and counted: multi-recorder declared 43 pairs but had 44; the
turnover reference-dimension variant declared 41 and had 42.
Both own-code candidates' replay planning retained the existing strict
count rejection. Two further clean-room controls on each profile
established the negative boundary: native rejected import without a
recorder and rejected apply of an unlimited LOB total dimension
(which had imported successfully). Both actual imported LOB stages
are refused by the own planner with an unindexable physical key.

An independent recorder owner-map audit compared 54 native snapshots
(including the combined Coverage, IR and AR controls); all 54 matched
the document-order outer walk and UUID-sorted local hash-map then
global hash-map insertion rule.

## Reproducibility and gate

- Red regression: `a528cc262bd67e690ee7b227cecfe9c8bac13018`,
  four positive contracts failed at the previously unsupported family;
  the missing-recorder refusal passed.
- Own File executable built from
  `ac13cc27352ea327d0a0a98bf4a5a5fabb4f9740`, SHA-256
  `9f9c061760f1f06d584ea65a1aad387126998ca2ed31ea0b5bd5ce7e110d69f0`.
- Final production candidate
  `298893714b9891737c2214a7e0706e639d0bf12c` changes only the existing
  physical context argument grouping and removes a redundant iterator
  conversion. All 34 replay receipts were byte-identical between the
  two candidates (including the two expected count refusals).
  The final replay executable SHA-256 is
  `ad9ec7154d4a4c3206fd1867edcba6f860040678613d7aa8727d45db36aabccc`.
- Immutable evidence index:
  `accumulation-register-evidence-index-298893714.json`,
  SHA-256 `c3cb661a49edceb301316bd46b03dafd1119dd78f8b560422a9b46c53fc2e9f3`.
  It lists every native manifest, raw staged/applied file, replay and
  own File receipt hash, the clean-room generator, harnesses and logs.
  The separate owner-map audit SHA-256 is
  `11ffa2f3c6dfa99e4ee8c31d81f0c0b150eaa9c16f174fde9d3ac7f7ddc9c29f`.
- `cargo test --locked -p ibcmd-restructure-engine --test bootstrap`:
  132/132. Recorder owner-map focused unit tests: 2/2.
  SQL Server logical-date renderer test: 1/1.
  Clippy all targets for restructure, engine and config-apply
  (`-D warnings`) passed. Physical adapter policy guard passed:
  the new family source has no guarded occurrences; only the central
  XDTO emitter has six explicit XML fingerprint increments.

## SQL proof boundary

The backend-neutral plan uses the same typed rows and schema for File,
MSSQL and PostgreSQL. The split seed is a logical calendar date
3999-11-01, not a publication clock; the MSSQL renderer test verifies
that YearOffset 2000 becomes 5999-11-01 once and that an overflowing
offset is rejected. This does not assert native SQL parity of the
actual AR option-row storage. Live MSSQL/PostgreSQL AR apply and
native SQL option-row comparisons remain pending separately.
