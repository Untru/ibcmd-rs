# Retained Document and ExchangePlan own reference fields — 2026-12-05

Issue #817. The shared planner admits a composed, additive own-field
transition for a retained Document and an ordinary registration-free
ExchangePlan. The latter retains its complete non-attribute descriptor and
member collections, generated Ref identity and original Node records. This
is not evidence for arbitrary retained owner changes or removals.

## Failing-first and targeted controls

`cargo test --locked -p ibcmd-config-apply --lib
populated_document_and_exchange_plan_own_reference_attributes` initially
failed with `Platform83: retained ExchangePlan registration owners changed`
(log SHA-256 `f168109f39469a08dd123ae2e6ae520cca69f20ac99c78700ce343f0b16d4ee8`).
The same test now passes both profiles with populated Document and Node
records, new empty reference fields, exact global name order, retained
registry and XDTO properties, backup and repeat checks.

`cargo test --locked -p ibcmd-config-apply --lib file_apply::structural::`
passed 21 tests, including the populated control and six negative profile /
descriptor combinations (changed own-node identity, code length or
distributed status alongside the new attribute). The negative controls
refused without changing the original File image or publishing a backup.
Log SHA-256 `8187b365aec25c427834a8657474bc3ad268bd06f26ba454eec01d057a35a32c`.
`cargo test --locked -p ibcmd-apply-check --lib apply_check::s1::` passed 17
tests, including the narrow own-attribute path classifier; log SHA-256
`05b6d88d24c3327836e8b5af4a6a72eba2bb0069cf2bcf0e34aa3dcbda741c00`.

## Sealed candidate matrix

Clean embedded commit `b56b2e8b2449ef46928eb16719121dc219aba121`,
binary SHA-256 `124f78cdbcf9e36e2425e5ff93cc7365870430ead421ce29e4d5868e4e5ad1e4`,
public fixture pin `0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`.
The SQL runner uses only the sealed candidate and bound SQL administration
and custody executables with a stripped platform discovery environment and
empty candidate PATH. No native 1C executable was invoked.

`python -B tools/own-retained-reference-owners-sql.py --binary <sealed>
--binary-sha256 <digest> --commit <embedded-commit> --execute --confirm-owned-targets`
(runner SHA-256 `e1b083755853937babf9182881a80f22e3361339bdadd6410123c1ce4f964ebb`).
Each of four SQL cases created a compact public configuration, seeded two
Document rows and one additional ExchangePlan node alongside the generated
own node, staged the two own direct-reference fields, and applied them.

| Backend | Exact profile | Populated owner rows preserved | Node / Document field number | Export, repeat, recovery | Receipt SHA-256 |
|---|---|---:|---|---|---|
| MSSQL | 8.3.27.2214 | 4 | 68 / 69 | exact | `af9c9bc33b7d0a73ee2d79dc09f95430a5da91b7e3bde240a05acdde1c1fd1ba` |
| PostgreSQL | 8.3.27.2214 | 4 | 68 / 69 | exact | `46620d46dfdfea34acd6ae8696ec07478f93d851123276244641159ac843b55a` |
| MSSQL | 8.5.1.1529 | 4 | 63 / 64 | exact | `5185ff1d6640ad309d7a36d007581286a08ce3f63ec94ddd0f7bfaa0906dcefd` |
| PostgreSQL | 8.5.1.1529 | 4 | 63 / 64 | exact | `bb87808a5400ce5f3426d91018b4af23332120f05178e100a8aa4e3d4fbe5deb` |

SQL aggregate manifest SHA-256
`b8612bea56ddc7fbcd54a2afb1feedf07fffeb0d9f55d90ae260f36aeea300ef`.
250 successful recorded SQL/custody/CLI steps. The complete SQL census
checks the unrelated relations, all original non-version owner values,
version policy, empty 16-byte-reference defaults, old DBNames entries,
owner-specific registry bindings and typed XDTO fields. All secondary
indexes and live PostgreSQL primary-key semantics are preserved. Exported
canonical XML is byte-equal to the edit and ConfigDumpInfo adds only the
two new attribute identities. Repeat leaves the complete census unchanged.
SQL Server restores the actual pre-apply backup; PostgreSQL restores the
actual generation-recovery artifact. Both restore the exact staged census.

`python -B tools/own-retained-reference-file.py --binary <sealed>
--binary-sha256 <digest> --commit <embedded-commit> --owner-fields --execute
--confirm-owned-targets` (runner SHA-256
`d4f05ded265802a858c3f1abd63a4271e16097428239c1292f84c851dcf6b3dd`).
Both File profiles passed ten commands each (create, initial import/apply/
export, edit import/apply/export, repeat, restored-copy reapply/export).
The canonical source and metadata identity census are exact, repeat is
byte-identical, the backup is the exact staged preimage, and a copy of the
backup reapplies and exports the same source. The CLI cohort complements
the populated and refusal-focused File engine controls above.
File aggregate manifest SHA-256
`97b380ba6dfec1583215c0df08bb6aa11595a1bb1b13309e59c45bcf8a7d7bec`.

## Broader regression and diagnostic correction

`cargo xtask affected --base 3ceed1dc4` selected the three modified crates.
The first `cargo xtask check --base 3ceed1dc4` passed format, workspace-crate
Clippy, root compilation and all 132 non-ignored `ibcmd-apply-check` unit
tests. It then found one diagnostic regression in `ibcmd-config-apply`
(438 passed, one failed, 15 opt-in ignored): the new owner identity check
correctly refused inconsistent decoders but did not use the established
`the two decoders disagree` diagnostic. The exact check remains strict;
the message now preserves that contract. Two explicit mismatched semantic
owner family/name controls were added. All 15 S1 gate tests, including the
previous failure and new controls, pass after the correction.

- First aggregate check: `ad3382030641877d759b606b6bf80af68e17ce11ea4eeb0a0a69a991d3bad065`.
- First complete config-apply log: `2bdfd518813d2ab6df8aaf1c1481034bb4f220a7264df51c1487deacd73b5525`.
- `cargo fmt --all -- --check` and `cargo test --locked -p ibcmd-config-apply --lib restructure::tests_s1::`: 15 passed, zero failed; log SHA-256 `2e6518ac624f9ed88da7828d00203fe31476231f7120cd40f96c28a06529be46`.
- Strict OpenSpec validation and the physical-adapter policy passed with no
  policy-baseline changes (log SHA-256 `e49e0ad8e0493cc1d31a5092e8cb8616b3d44d51b9c95c6964824e91e2a79d6c`,
  `b40fcc951a5cd09672416afd034906ff4743c8939439c8b6071ca166f47e6d07`).

The six-case matrix is the sealed candidate before the diagnostic-only
correction; the correction does not alter admission or publication. The
complete check must still be repeated: the final three-package check and
required CI are not claimed green. The PR remains draft.

## Per-run cleanup

All four SQL databases were dropped through bound custody and their absence
confirmed. All six case reports confirm successful disposable scratch
removal, including SQL staged/output source trees, backups and recovery
copies, and File databases, backups and exports. The measured scratch
bytes removed (excluding physical database files freed at SQL drop):

| Profile | MSSQL | PostgreSQL | File |
|---|---:|---:|---:|
| 8.3.27.2214 | 5,403,106 | 3,508,145 | 18,964,399 |
| 8.5.1.1529 | 5,408,895 | 3,513,894 | 18,971,348 |

The aggregate manifests retain the exact per-case deleted objects, sizes,
free space before/after scratch removal, source hashes, SQL census digests
and minimal step logs. No full application database or configuration
export was retained by this matrix.

The sole owned Cargo build directory was cleaned with `cargo clean` and
verified absent: 6,075 files (3.6 GiB; inventoried 3,853,616,635 bytes).
Free space on the build drive increased from 343,014,391,808 to
346,449,027,072 bytes. Cleanup receipt SHA-256
`57d129f6902a0a305d90afa67076568eb2cada27ca29d26bb2ae6043609c90dd`.
The only remaining disposable artifact is a 1,472,632-byte Node compile
cache from strict OpenSpec validation under the owned temporary root;
its deletion was refused by the execution policy. No bypass was attempted.
No new Node cache or next resource-intensive run is started until cleanup
is possible. Necessary compact logs/manifests are preserved.

## Remaining scope

The positive additive owner cohort is proven on all six backend/profile
combinations. The full owner transition remains open: SQL rejection
controls for mixed descriptor/registration edits, own-field removals and
type changes, historical 1529 allocation cleanup, other structural owners,
distributed registration and arbitrary composition require separate
implementation and acceptance. This evidence does not close issue #817.

## Fresh File retirement cycle (2026-12-05)

The public XML preparation gap was reproduced (apply refused an absent
inline deletion census) and corrected in the shared staging route. It now
derives distinct flag-1 inline member retirements from the active descriptor
preimage and complete effective postimage; physical Config removals remain
flag-0. Moved/live aliases are refused before staging rather than called
retired. The repeated selected-import proof uses the active, not already
staged, preimage so an un-published addition is not reported as a deletion.

Sealed clean `b958f5af57670f8aa6c01e89a2a8640b858504c5`, binary SHA-256
`f954758062e016bdab7eaca3d09ec60f0450a5b68a42f0761041d1b3b9196943`.
`tools/own-retained-reference-file.py --owner-fields --retire-fields`
completed both exact profiles 8.3.27.2214 and 8.5.1.1529: 28/28 public
CLI steps, including initial import/apply/export, edit, retirement, repeat
and restored-copy reapply/export. Source identity checks passed; no native
invocations. These are separate from the populated File engine structural
tests and from pending populated SQL retirement evidence.

Manifest `own-retained-reference-file-1158b39dea7444708bd0660a6fbc9ac4/manifest.json`,
SHA-256 `666f8f2a8fa93e6b2724600e72e30869496ca67571224e07fa831b5785d53da2`.
Both owned case directories independently verified absent after immediate
cleanup (19,754,873 and 19,764,610 bytes removed, respectively; only the
9,879-byte manifest retained). The previously recorded small technically
blocked Node cache remains accounted under the revised immediate-cleanup
rule; no bypass or new compilation cache. Adequate space was checked before
the later runs. SQL data/recovery and remaining historical allocations are
still measured separately; #817 remains open.
