# Live ordinary extension staging and settled apply on PostgreSQL — #903 / #909

Tested master `7a44c9e285ce7fe745e3d6919b345bc7c9fca3d8`
(tree `e1af3cb6cb36368a6488f14b3d282c2d2afc0bfb`) with the audited
Windows CI binary, SHA-256
`43f30dee567654a6f5f210548c7bf7af53582ca4deb2464578fd5efcb18c6b10`.
The two profiles were exactly 8.3.27.2214 and 8.5.1.1529.

## Fixture and independent checks

Each run created a new local disposable PostgreSQL database for the exact
profile. The retained synthetic extension control supplied the complete
three-row registry and nine physical active CAS rows. All were replayed
into initially empty relations, with exact input hashes and no subset
selection. The control index SHA-256 is
`dae62000f0dcf34a94ea5c2e9e45fde85c2f5a2ad1da3b27127e89ed97967f97`;
the per-profile manifests are listed in the [held snapshot
evidence](existing-extension-apply-909-pg-settled-20261207.md#independent-witness-audit).
This is fixture setup, not an extension registration or a positive
publication witness.

The captured cohort contained an experimental distributed/profile row.
The documented `ibcmd-rs config extension update` command restored that
synthetic row to its ordinary test settings: active, safe mode enabled,
unsafe action protection enabled, not used in a distributed infobase, and
no synthetic profile assignment. No access policy, server settings, or
opaque state was manually changed. The full result excluding only the
selected row was unchanged and the update repeated as a no-op. The fixture
kept all three registry rows and nine active CAS rows.

Source I/O used only the audited `ibcmd-rs` binary. An independent
read-only repeatable-read SQL snapshot covered the public catalog,
relations, columns, indexes and complete regular-table rows, with stable
ordering. Non-stage comparisons excluded only the `configcassave` rows;
the stage relation's catalog remained covered.

## Observed results

| Scenario | 8.3.27.2214 | 8.5.1.1529 |
| --- | --- | --- |
| `config apply --extension` on two settled named extensions, repeating the first | 3/3 no-ops, full snapshot unchanged | 3/3 no-ops, full snapshot unchanged |
| `config export all-extensions`, then import the unchanged bundle | Three children, six authored files; import no-op | Three children, six authored files; import no-op |
| Change only the authored Version of one child; run `config import all-extensions` | Three physical prepared rows, non-stage snapshot unchanged | Three physical prepared rows, non-stage snapshot unchanged |
| `config apply --extension` on the prepared child, twice | 2/2 refused; prepared full snapshot unchanged | 2/2 refused; prepared full snapshot unchanged |
| Repeat bundle import against pending stage | Refused; prepared full snapshot unchanged | Refused; prepared full snapshot unchanged |

The independent prepared read found the selected namespace only, with
exactly one manifest, root, and role row. It checked part and attribute
values, payload length, corresponding timestamps, and both manifest
SHA-1s against the actual packed bytes. The external profile root inflated
to the edited Version exactly once, the role remained byte-identical to its
active object, and the replacement root was absent from active CAS.

| Receipt | 8.3.27.2214 | 8.5.1.1529 |
| --- | --- | --- |
| Active authored files SHA-256 | `b945ffecc8af7db6abb8de33a957ee816de0375c42ab0d26731e16b9bf00d634` | `2d901fd5d4a2cbf536ed078a0e9bdaee548d574b39ac0eb8895c8c4ea8ad4ee0` |
| Edited authored files SHA-256 | `1cafc5325b82b3f13c116b200f0fc796b0be85bbb2b70265fb60adca00ed447f` | `77953107d07bc910fc03298c4d1c4587a212913b90aa1a2aa8bc49d9998e647b` |
| Prepared root SHA-1 | `44ecf1159facaed9d36052b3db29e7e513ced5b3` | `766a8f22ea39bfc7893fc6db6c19090bd620ec88` |
| Prepared role SHA-1 | `4b585b7620a6a05c6239041182ff4d916c93fc5a` | `ae28ff09a76e99775ee05bca78d8ff707d60b6eb` |
| Packed manifest SHA-256 | `31a82063762389136a2b1b87c4112c8531b62beef2801e01757ac4098b64918a` | `134d1673430e3ff683783dda02c7c432432c68084191d488a2d09058d8ca4ebb` |
| Unchanged non-stage SQL SHA-256 | `a1e050e0db608518e0000eaef6b332dff9283d68e0e6acf67ff156ac51bd6df2` | `0e188cafe7464f022b87ccde7f107c12a8fa91df19c80e89fb8008f324030f53` |
| Complete prepared SQL SHA-256 | `b8ff527e3cbd9303897a60f2b88d5966ed8cff4001912a58fd5a021ffe831368` | `1ee848355e35dd29ac81e68619548d8c9298f43b753d5ecfb7db4ee22c62040f` |

Both prepared apply runs and their repeats raised the same explicit
missing-independent-lifecycle diagnostic. They did not activate the
change. The previously measured [mixed-cohort refusal](existing-extension-apply-909-pg-live-refusal-20261207.md)
remains a separate negative control.

## Cleanup and remaining acceptance

The exact owned database in each cycle was absent before creation. After
closing its connections, cleanup verified the bound OID and zero active
sessions, dropped it, and independently checked that the DB, its physical
directory and the exact owned scratch directory were absent. No backup or
separate build cache was created.

| Profile | Removed DB bytes | Removed export/scratch bytes | Free E bytes before → after | Free F bytes before → after |
| --- | ---: | ---: | ---: | ---: |
| 8.3.27.2214 | 10,761,919 | 15,641 | 242,883,616,768 → 242,883,616,768 | 261,881,847,808 → 261,622,505,472 |
| 8.5.1.1529 | 10,753,727 | 16,073 | 242,881,589,248 → 242,881,064,960 | 261,622,505,472 → 262,836,764,672 |

Free-space observations include other parallel work on the same machine.
Only the compact reproducer (22,160 bytes; SHA-256
`028fedfe4dad05ef471a1ce60d76ba110575b6cedba2b47e8fec46ad40189867`)
and successful run receipts were kept as evidence.

Content-changing PostgreSQL apply still needs an independent, measured
applied postimage of a nonempty ordinary stage on both exact profiles: the
selected registry epoch/clock and root/version, active CAS changes and any
final marker, exact stage consumption, retained peer/service/core state,
and the repeated result. The safe refusal remains in place; this receipt
does not complete #903 or #909.
