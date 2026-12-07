# Bounded populated File Enumeration recovery (#884)

2026-12-07. Base `a91955a36383cdea03cd1a7a711b126bde68d265`.
No native executable was run. The retained independent status-200
interruption index `native-repair-interrupted-ru-20261203/index.json`
describes the two real full synthetic configurations. It remains immutable.

| Recorded profile | Status-200 captured image SHA-256 | Pending / nonempty relations | Observed populated families |
| --- | --- | --- | --- |
| 8.3.27.2214 | `6552248e50550e25e97a4a4e1f9b61aecc6334c33736427033bb4fb5dbf5503a` | 341 / 13 | 12 Node, 1 ScheduledJob |
| 8.5.1.1529 | `9b8198b7b2b373965177a8b8895ab2d12d0cc1da0e69ecc9106e6ea03e4a2c96` | 358 / 16 | 14 Node, 1 ScheduledJob, 1 Enum |

The 8.5 image hash was independently checked. Its pending enumeration
relation had one reference (Binary16, nonnullable) and its ordinal
(Numeric(10,0), nonnullable), with one unique reference index. Applying
the existing reference storage byte-order rule back to its one physical
reference identifies the single declared value in the pinned public
8.5 combined `CovPaletteEnum.xml` (`1b8b7e1cbaf73792f13cfa95cd6f5439f9b061ad520d3ac3f50fb80bc9fcca49`);
the captured ordinal and source ordinal were both zero. This establishes
the ordinary generated-row shape from an actual populated pending table.
No private descriptor bytes or recorded value UUID are copied here.

The complete retained captures include prospective EDS Files service and
other seed cohorts. They are **not** the compact positive donor fixtures,
and the full application/recovery route does not become admitted by this
increment. There is no independently observed populated compact 27 Enum
interruption; the 27 positive control below is synthetic with a real own
File apply donor, not a claim of a newly measured native interruption.

## Regression and proof

The existing schema/held preimage checks still bind exact declarations,
planned first relations, original core and the complete pending catalog.
An empty pending relation remains unchanged in contract. For nonempty
relations only the schema-owned ordinary Enum shape with exact full
physical indexes can be admitted. The corresponding plan-bound generated
record group must match the physical definition and every reference and
ordinal. Compare complete typed sets and count, not traversal order; reject
duplicates, unsupported cells, wrong or missing/extra generated records.
No other populated family is admitted, and no tenant/application/opaque
record is normalized, invented or discarded as a seed.

The additional defensive index guard also verifies the actual native
index key content through the same held File write descriptor, and checks
the returned total key census against the checked product of the exact
generated row count and the full expected index-definition count. The
positive multi-index fixture asserts this independently before recovery
and after resumed application. The combined candidate `70242f80` exposed
the initial mistaken single-index census assumption in the complete
workspace test: 265 passed and one failed; the actual synthetic pending
donor with three rows returned six verified keys, not three. The retained
historical image's one visible reference index is not the full own donor
definition. This correction preserves the full expected-index definition
and per-index live-key comparison, without admitting partial definitions.
Existing FileDB index verification tests exercise malformed index shapes
and shared index pages; no additional raw corruption of a retained image
is used. Combined local CI is required to verify this follow-up.

The real File control on each profile uses a copy of the small measured empty core
template, synthetic descriptors authored via the same pinned enum
fixture helper as existing first-publication tests, an independent full
own apply on a donor, and then a test-only prepublication status-200
construction from that donor's exact schema, mobile record and generated
rows. Expected reference bytes and non-UUID-sorted ordinal sequence are
asserted independently of the repair comparison. Wrong reference, wrong
ordinal, partially missing row, extra row and a row in the declared empty
Enum each fail without modifying either the actual File or existing
backup. A reverse-ordered exact populated generation repairs, preserving
complete stage and service/core rows; its backup equals the whole held
preimage. Repeated repair is byte-identical; subsequent real own apply
recreates both Enum tables with the donor's exact schema and complete
rows. Repeated apply and repair preserve the entire published image and
backup. The pure type/census regression separately rejects duplicate
pair, nil/wrong-width reference, noncanonical/negative ordinal and wrong
cell kind (a physical unique index already rejects duplicate references).

```text
cargo test --locked -p ibcmd-config-apply --lib populated_ordinary_enum_repair_preserves_stage_and_recreates_exact_donor_rows -- --nocapture
```

RED: 0/1, on the unmodified empty-only production rule after the real donor
and tamper controls, `pending File relation _ENUM54NG contains unrepresented initial/application rows`.
Initial fixture construction run exposed a case-sensitive donor table-name
lookup before entering recovery; corrected in the test, not the product.

```text
cargo test --locked -p ibcmd-config-apply --lib file_apply::repair::tests:: -- --nocapture
```

GREEN: 2/2, including both actual File profile controls and ten physical
tamper refusals total; 0 failures, 0 ignored, 10.15s test time.
Final rerun after placing the test in the conventional test-only module:
2/2, 0 failures, 0 ignored, 8.79s. `cargo fmt -p ibcmd-config-apply --
--check`, `git diff --check`, physical-adapter policy and strict OpenSpec
validation of `replace-native-configuration-operations` passed. The initial
policy attempt identified the custom test file path; the test was moved
to the existing `#[cfg(test)] mod tests;` convention without any policy or
baseline changes.

For this narrow targeted run only the two required public enum template
XML files from the exact pinned `1c-fixtures` commit
`e059932b527bc6e7e3f33916a30c225039076588` were present in the separate local
test worktree; their Git blob identities matched the pin
(`6af041c9e58d0e6128b23b0b500e06814d2d54ce`,
`c0c229d7c853f2bc60aa584248090d5914539ef9`) and physical copy hashes matched
the original. The full pinned fixture checkout and outer integration gate
remain part of the combined review/CI, not this targeted crate run.

## Cleanup and remaining scope

Each build/test command had a unique temporary root. All four actual test
runs (including harness-only initial failure and valid RED) reported zero
scratch children and verified absent root after test cleanup. Observed F
free bytes before/after: 254923608064/253440065536,
254498881536/253825318912, 249259061248/246254239744,
245110677504/245110554624 (other agents concurrent).
The unique build cache was retained only for immediate RED/GREEN and
removed after final narrow checks: 1,947 files, 914,551,745 bytes, verified
absent after `cargo clean --target-dir`; no reparse points or active users.
F before/after cleanup 245110419456/245974421504 bytes. Both temporary
pinned XML copies (4,441 bytes) were exact-hash checked and removed;
absence confirmed. The strict OpenSpec dedicated npm cached payload and
npx key were removed; its remaining 73,791-byte log-only root was not
removed because the recursive cleanup command was blocked by policy.
All dedicated validation temporary roots were removed and verified absent.
No SQL database, native tools or other agent artifacts were used. This increment does not close #884, admit
generated Node/Job or other populated generations, EDS prospective service,
durable SQL Server interruption, full native parity or unrestricted repair.
