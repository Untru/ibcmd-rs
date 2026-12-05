# Retained direct-reference family matrix — 2026-12-05

Issue #817. The common structural planner now supports one-column direct
reference additions to populated plain Catalogs whose retained target is a
Catalog, Document, Enum, characteristic/account/calculation chart,
BusinessProcess, Task or non-distributed ExchangePlan. The BusinessProcess
secondary route-point table is bound separately to its actual generated
identity. This is not a claim that every structural transition of every
target family, or a reference to a new target in a mixed transition, is done.

## Failing-first evidence

- The original File mixed-target case refused the ordinary ExchangePlan
  (`existing application nodes require their shared change-registration
  transition`, log SHA-256 `a5f776f4117a72982dfb59a3c4b90a507d4090207f4f3d54abd79b5ee6073b10`).
  With the ExchangePlan removed, the same stage refused the generated Enum
  Ref (`direct incremental reference target family is not measured`,
  `d982b53fdafec1a8e1ab4f0821743fd480411c8211cdfb5368ed0826f56ed801`).
- A real 27 MSSQL sparse ConfigSave stage then refused at `reference
  descriptor binding`. Its exact staged SQL census remained unchanged.
  The own-only dry-run diagnostic receipt (including cleanup) is
  `e44b54085e71cfba191c627b05db89694ac66d9909192307455da221c0189c07`.
  The SQL reader's unit regression initially returned only `first` instead
  of `firstsecond` for a multipart retained descriptor
  (`dbd7b2dab0454bc852867c3afca1d6c0ab124a2c395f56b030df679368f0f725`).
- Once sparse-stage binding was fixed, both 27 SQL cases passed but both
  explicit 1529 cases refused the old string-only reusable-name gate
  without changing the stage (`0f0de8cac78f17fe35248e38964eb1166e3cc533c1aa79a35e13a670c1ac8258`).
  The exact 1529 File positive test failed at the same gate
  (`6c2d17906442f602b1e8fa841cbf821bbcab12ac486c16fa401791308e20870a`).

## Sealed own-only SQL round trips

The sealed build `b0137971e2a570598e6c46db2b33717984aa8b3d`
(binary SHA-256 `0729efa28581964f87b2b032a9b97da576df02c003a5db46a3d34522030cf13b`,
embedded commit and clean flag verified) uses public fixture pin
`0b42ad11c12cbeda47e11495a2dfcabd8171ac9f` and
`tools/own-retained-reference-sql.py` (SHA-256
`2cee4e551e704e3f40808b036e1d2350a08d9f50c7d80ee154c7794143082c5e`).
The runner uses only its sealed candidate and bound SQL custody tools,
empty candidate PATH and stripped platform discovery environment. No native
platform command was invoked. Each case created and applied a compact public
configuration, seeded two Catalog rows, staged nine direct reference
attributes from the existing metadata graph, and published them atomically.

| Backend | Exact profile | Rows preserved | New reference fields | Export, repeat, recovery | Receipt SHA-256 |
|---|---|---:|---:|---|---|
| MSSQL | 8.3.27.2214 | 2 | 9 | exact | `d3772fea6ea303fa307f228eca0cd86daf9fb5292a838e86bf0856e50c5c9218` |
| PostgreSQL | 8.3.27.2214 | 2 | 9 | exact | `fe175e7fb0d8ffa7b22ff2f2f4422998d6b997e53b29acb5fea92463f2fd43ae` |
| MSSQL | 8.5.1.1529 | 2 | 9 | exact | `9678c421ddb9b573fb2948412e070b5efeb16f9a64add6d3ae7c93d9d7f36e68` |
| PostgreSQL | 8.5.1.1529 | 2 | 9 | exact | `1b4d6d0d9f5302b7474c405979063d3de9bb1c87c77db5cc335baad906406447` |

Aggregate manifest SHA-256:
`447db13b59b74d0ff6f070cfc388be88c86f1b1c5aed219075820949c91c559d`.
Command: `python -B tools/own-retained-reference-sql.py --binary <sealed>
--binary-sha256 <digest> --commit <embedded-commit> --execute --confirm-owned-targets`.

All newly allocated physical fields contain the empty 16-byte reference;
the old non-version values, unrelated relation rows/columns/indexes, own
ExchangePlan node, exact Ref XDTO properties, and all prior DBNames entries
are preserved. The host's auto-generated PostgreSQL primary-index name may
be reallocated; its live valid PK constraint, unique btree columns, and all
secondary indexes were checked separately. The source XML output matches
the authored canonical edit exactly, and ConfigDumpInfo preserves retained
metadata UUIDs with exactly the nine new declarations. Repeat is a complete
no-op; SQL Server performs a verified backup restoration against the same
owned database files and PostgreSQL executes actual own generation recovery.
Both recover the complete pre-apply staged database census exactly.

The 27 profile appends `Fld68`–`Fld76`. The exact 1529 profile reuses
63, 64, 66, 67 and then 68–72, keeping Consts65. The global reusable-name
rule has independently measured 1529 string-field evidence in
[the exact allocation cohort](existing-mssql-851529-catalog-20261203.md).
The chart reservation count is shared with the existing measured initial
schema builder, and the full reference ledger binds physical tables and
direct fields. The older raw PostgreSQL direct-reference oracle is
8.3.27.2214 and **8.5.1.1150**, not 1529. The new 1529 results are actual
own-only lifecycle proofs of the exact-build policy; this is not a fresh
native mixed-reference byte-parity oracle for 1529.

## File, refusals and targeted verification

The two File positives run both exact policies, with and without the
ordinary ExchangePlan. The fixture now includes self-reference and
cross-Catalog references in addition to the other retained Ref families,
an existing populated scalar field, exact old DBNames and computed new
name allocations. It verifies every unrelated physical column, row and
index, exact R type entries, XDTO properties, empty values, source stage,
byte-exact backup and no-op repeat. Three exact-1529 physical File refusal
controls corrupt the trailing header, an existing direct-field identity,
and an unrelated retained table allocation. None publishes or alters the
previous backup. Missing/duplicate descriptor parts, ambiguous graphs,
route-point bindings and a drifted Node census also remain checked.

| Verification | Result | Log SHA-256 |
|---|---|---|
| `cargo test --locked -p ibcmd-restructure-engine --lib` (reader fix) | 205 passed, 1 existing opt-in ignored | `e31b0a66b54035bdebf53c24bbfce7fca4f55b2c2ada1b78b12e0351a94fb4ca` |
| `cargo test --locked -p ibcmd-config-apply --lib file_apply::structural::tests::` | 19 passed | `40f9b8c66df450294fd636c3294564ef7d5d8a6b4777b7e71ee962dde86b2192` |
| `cargo test --locked -p ibcmd-config-apply --lib populated_reference_additions` (self/cross expansion) | 2 passed, 4 platform/cohort states | `18225316e96e74c0885a40dbc92ea44f86562376bdaa51dab00f39037e7863c5` |
| `cargo test --locked -p ibcmd-restructure-engine --test bootstrap name_allocation::` | 3 passed | `7ea56bc5508067407dacac35a981f61d24c4c3d2d71250ec657398e29e7ac5ff` |
| `cargo clippy --locked -p ibcmd-restructure-engine -p ibcmd-config-apply --all-targets -- -D warnings` | pass | `8e7ea3946bbe75d69c651c804d502f49a125a7a58f5321c0adc64153fc29fc97` |

The same sealed binary also passed **2/2 actual File CLI round trips** using
`tools/own-retained-reference-file.py` on 8.3.27.2214 and 8.5.1.1529. Both
cases executed ten own commands each: create, initial import/apply/export,
edit import/apply/export, byte-exact repeat, restored-copy reapply/export.
The nine new Ref declarations and retained UUID census match, the authored
canonical XML is byte-exact, and the backup is byte-identical to the staged
preimage. A separate owned copy of that backup was reapplied and exported
with the same exact source result. The CLI cohort complements the populated
File engine controls rather than claiming that the CLI cohort seeded rows.
Aggregate manifest `01c47b8a635666e40f0b528336e9b402eddf7e206ef8791353c6a468bb6e5819`,
runner SHA-256 `ec25290733739e211e9b2eb226b570eecb7d0a2842549c62a0f971aa3f44aa94`.

## Integrated check and cleanup

`cargo xtask affected --base aeec350bd` selected the three affected crates.
`cargo xtask check --base aeec350bd` passed all six steps (format, workspace
crate Clippy, root compile and three packages' complete test sets). 1,082
tests passed, none failed; the existing 48 opt-in ignores are unchanged.
Strict OpenSpec validation passed, and the physical-adapter policy passed
with no baseline changes.

| Package | Passed | Complete log SHA-256 |
|---|---:|---|
| ibcmd-config-apply | 491 | `cd91dfe40fbe7d6114e501c4a4bc35550a8ef5a35bf1a87dc7c809dde73d6e30` |
| ibcmd-restructure-engine | 451 | `882b0727a929f0debaac5011892b22be9c88d2255f4259734e5a3acc1f33d825` |
| ibcmd-schema | 140 | `248374e8aee57804a5e27bd36e3e4c843e14d2340ab5602fdbe25f84716e5839` |

Check receipt SHA-256 `6565d57b263994833a6a96e5cecc71640a4f8384d9e844d1e5f601b530e00f6e`;
strict OpenSpec log `e49e0ad8e0493cc1d31a5092e8cb8616b3d44d51b9c95c6964824e91e2a79d6c`.

Across the failing, diagnostic and successful SQL cycles, 13/13 owned
databases were dropped with verified absence and all one-use SQL/source
artifacts were removed before advancing to the next case (45,063,581
transient bytes, excluding released database storage). Both File CLI case
roots (37,691,661 bytes) were also verified idle and completely removed.
The isolated Cargo target was cleaned after the final run: 6,186 files,
3.9 GiB reported by Cargo, 3,794,694,144 actual bytes reclaimed on its drive;
the disposable temp directory is absent. Cleanup receipt SHA-256
`dc9fe500d6c7a4be7602304d8e3d77d7054b75ff7512e7da6ddd40f336828946`.
Compact manifests and logs remain (787,157 bytes at the checkpoint); no
full exported tree, test database, backup or isolated build cache was retained.

Composite/defined-reference structural changes, new-target-in-the-same-stage
transactions, historical ledger cleanup and broader owner/table-part,
register, distributed registration and runtime/user transitions remain open.
The issue and overall all-configuration acceptance stay open. Required CI
and independent review still apply to the final PR.
