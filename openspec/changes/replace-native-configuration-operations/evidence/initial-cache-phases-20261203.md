# Initial TypeIndex and HelpProps composition (#817), 2026-12-03

## Native evidence and scope

The first-publication family implementations admitted independently measured
layouts, but their service entries were initially introduced in different
orders when families were combined. The existing native GUID-map traversal
depends on the insertion sequence, particularly across hash-table growth.
This change only supplies the first-publication class/property phases to
that existing traversal. It retains section-member order, property payloads,
global type-dependency insertion, and the incremental-cache implementation.

The matching order was derived from the four frozen combined public
Coverage snapshots (8.3.27.2214 and 8.5.1.1529, English and Russian), then
checked against 190 earlier valid native controls. The type-index class
insertion sequence is a matching hypothesis, **not** a unique inversion of
the native unordered-map dump. Filtering it to the present classes and
applying the existing iteration rule reproduces every observed class order:
190/190 earlier snapshots (23 distinct inventories), 4/4 full snapshots
(25 classes each). The actual member-key orders in the four complete
snapshots also match the independent registry-preorder traversal per class.

The HelpProps traversal groups owners by the first contributing property,
preserving registry preorder in each phase. In particular, a QuickChoice
enumeration is introduced earlier than a reference-only enumeration; a Task
introduced by an inverse business-process link precedes ordinary Task
owners; subsystem tree preorder precedes exchange plans; owned-form roles
are deferred until after command groups. The final type-dependency map and
global entry retain the existing procedure. This predicts every key in the
190 earlier native controls (including owned-form roles) and every key of
the four complete Coverage snapshots. Hashes are SHA-256 of the exact
compact JSON array of serialized keys, not of a sorted set or of the
complete service row:

| Native platform | Locale | TypeIndex class order | HelpProps key count | Native and modeled HelpProps key-order SHA-256 |
| --- | --- | --- | ---: | --- |
| 8.3.27.2214 | English | Exact | 777 | `54525783f4334ff4bf632bcdf0ec8e76291bcb988932265220f28cf2e16b91d0` |
| 8.3.27.2214 | Russian | Exact | 777 | `54525783f4334ff4bf632bcdf0ec8e76291bcb988932265220f28cf2e16b91d0` |
| 8.5.1.1529 | English | Exact | 1196 | `91913959033bfd40a3865fe1583e52c932b3bec1e828bf43e7d460b47494e256` |
| 8.5.1.1529 | Russian | Exact | 1196 | `91913959033bfd40a3865fe1583e52c932b3bec1e828bf43e7d460b47494e256` |

Frozen audit receipts (not committed raw snapshots):

* `combined-order-audit-v1.json`, SHA-256
  `fd6a6883c03b634f9d09bba53085b8528eefcc895de9e09b493e4a099fe021dc`.
* `matching-native-order-receipt-v1.json`, SHA-256
  `b3e20ff67a2bc3111dfe0c0ee7a1a4bd41f94222b964e783fc7799b0a6e2b5a8`.
  This records each of the 190 prior checks and the four full checks (with
  native and predicted full-inventory key-order digests), from read-only
  saved native rows.

No Synonyms traversal change was necessary: the existing per-class traversal
matched the observed full and prior section-key orders (32/32 and
1,520/1,520 sections). This is not a claim of exact values for every
localized property or of independent application acceptance.

## Test-first verification

The two mixed regression tests were committed separately against base
`8d1358cb36c184199ec0dca24b497987a1c055ba` in
`360d4f84d`. On both old and new code the synthetic input is admitted
through the first application plan; on the old code both comparisons fail:
18 TypeIndex classes and 113 HelpProps keys in a hash-growing mixed
cohort containing chart, register, business-process/task, enumeration,
owned-object, form, and global dependency contributions.

* RED: `cargo test --locked -p ibcmd-restructure-engine --test bootstrap cache_phases:: -- --nocapture`
  (both tests failed at native order assertions, not plan admission).
  Log SHA-256 `d482de7889b008d5420d4189b97ff06c5630c5d9523a9650508dd84ae2b5ce28`.
* GREEN: both mixed tests pass on both platform profiles. The independent
  frozen-inventory test also checks all 24 distinct observed class
  inventories, represented by schema class IDs rather than application UUIDs.
* The complete bootstrap harness: 167/167 PASS. Log SHA-256
  `c58ec64287a31083eab875e765e7b273413908ed24e4478ada2bfd3c98a1e4b3`.
* The unchanged physical-adapter policy guard passes. No policy baseline
  refresh is required.

This component does not claim completion of #817: the independently
integrated planner and each backend must still compare and apply the full
stages using the complete current implementation.
