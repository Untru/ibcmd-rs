# Existing Enum order: SQL Server publication and recovery (#817)

The [failing-first SQL Server control](existing-enum-order-mssql-failing-first-20261204.md)
is now green. This joins the same [shared/File projection](existing-enum-order-20261204.md)
and [PostgreSQL executor](existing-enum-order-postgres-20261204.md); the
retained value-order requirement is exercised on all six backend/profile
pairs, not the complete enumeration membership or wider family lifecycle.

## Live SQL Server controls

Sealed candidate commit `1c28b00cd3d8af7633696de4f7de737f0efe9840`, SHA-256
`e0c9418377ca72eb77e6b293807c66eaf1f5d327d9ab6e0d2742984304ea5257`.
Fixture pin `0b42ad11c12cbeda47e11495a2dfcabd8171ac9f`.
The first candidate's regular reorder apply, source and physical catalog
passed; the test then incorrectly interpreted SQLCMD's translated database
context message as a row count. That disposable base was removed. The
test-only correction (`a84e14632b32796ad920f26fc3e28f86ae5d688d`) uses an
exact qualified owned table and separate custody labels. Incomplete run
receipt index SHA-256 `edb6c5a5514568665a13bb0504e475d8f9b2ee39454f46015d1721d5d3a7ea2f`.

The same sealed production binary passed the complete two-profile runner
`tools/own-enum-order-mssql.py --binary <sealed candidate> --binary-sha256
<hash> --commit <full commit> --execute --confirm-owned-targets` (dry-run
otherwise), corrected runner SHA-256
`db10fd0cd81601b06713087bb60c89815e4a723109babfe6301eb0387df68498`.

| Profile | Case receipt SHA-256 | Removed scratch bytes |
|---|---|---:|
| 8.3.27.2214 | `b04b6fbd6d74f5b42c067b490e87582fd78c43b58c16c851a9d5f24627853f7f` | 6,949,691 |
| 8.5.1.1529 | `269cf684997b9ad71188b08bc742a1a6bc5aa57537fa149deb4b3dc4a4e418dc` | 6,955,303 |

Green index SHA-256 `62e764f9e71f624d8792a7a2a07d2857158ad71adc6fc81267f24085da590b84`.
For both exact profiles:

- Initial create/import/apply and canonical export succeed without the
  platform in PATH. Retained import changes exclusively ConfigSave.
- Shared Enum order proof binds the complete active/staged descriptor
  census, Registry/XDTO, DBNames and published schema. The independent
  preflight and actual transaction hold the generated rows and catalog
  identity; the exact typed S1 reason is consumed, never blanket suppressed.
- Apply changes only the one generated ordinal relation and normal
  configuration/service epoch. Complete table/index catalog, reference UUIDs,
  DBNames, and all unrelated data including a populated independent control
  table are unchanged. Source bytes and ConfigDumpInfo identities match.
- The own executor seals `enum-order-runtime.json` and the exact guarded
  `enum-order-restore.sql` on the transaction's actual precommit session.
  The commit-confirmed receipt is written only after the verified COMMIT.
  Exported work SQL for this route deliberately leaves the transaction open;
  its own executor, not an unsealed external commit, completes publication.
- Drifted generated postimage is refused by the sealed inverse, with the
  exact database unchanged. Genuine recovery (executing the own-generated,
  hash-bound SQL artifact through SQLCMD on the disposable SQL target)
  restores the full earlier stage, all configuration rows, generated
  ordinals, caches and physical catalog. A second recovery refuses because
  the original expected postimage no longer exists. No native tool involved.
- Reapply and repeat succeed, repeat is an exact data/catalog no-op.
  A validly stored wrong active ordinal refuses before even creating a new
  recovery artifact. Once restored, the inverse source import/apply returns
  the original source, ordinal rows, caches, identity census and all
  nonservice data. No table or index is recreated.

The runtime journals retain only a generated-row transition and guarded
inverse, with the full original/postimage configuration bound by hashes.
The normal manifest-only option does not emit executable recovery bytes.
Neither a fresh SQL Server backup nor a native configuration application
was used for the qualified permutation.

## Cross-backend regression

The same binary repeats the complete PostgreSQL runner on both exact
profiles after moving the ordinal-map validator into the common typed
transition. Both passed, including exact recovery, stale row and artifact
refusal, inverse and repeat. Index SHA-256
`bb2fc935146a055f47a37106da122cc2154f7a4ff10d58f95d1cc3a69bc1342d`.
Cases: `91541fede7a6a4877f1156559e978b2ea2ba877931e30ab707de3bc8d29e1597`
and `1da34cdc55e246ac1a0d207cff8cdbed2368782e7f2c094f6134c519bd8c9de6`.

The strengthened `file_infobase::own_file_existing_enum_value_order_roundtrip`
also passes both exact profiles: the backup bytes equal the entire original
staged `.1CD`, that backup is reopened in a separate disposable database with
exact old generated rows/caches/other tables and pending stage, then the own
CLI replays and exports the intended source/identity census. The recovered
copy is immediately removed. The original File inverse and repeat controls
remain green. This completes the retained-permutation recovery matrix.

All five uniquely owned SQL databases of this cycle, including the test
harness failure, were dropped with absence verified. Intermediate source,
snapshot, recovery and runtime scratch removed after each case; compact
receipts and log hashes remain. There were no native configuration calls,
runtime registrations or private configuration/fixture changes.

## Final local gates and cleanup

- `cargo xtask check --base 12188c0db07498e76e8e7a3184e20ef6f549e49a`:
  five green steps, including format, workspace Clippy, root compile check,
  482 config-apply tests and 445 restructure-engine tests. The new offline
  positive/negative ordinal DML assertion forbids relation deletion,
  insertion or DDL and rejects an altered identity set or unchanged order.
- Final `cargo fmt --all --check` and
  `cargo test --locked -p ibcmd-rs --test integration --no-default-features --
  file_infobase:: postgres_config_recover_cli::`: 81/81 passed, including
  the stronger File recovery test and the two PostgreSQL recovery CLI gates.
  Total 1,008 passing tests, zero failed; existing ignored tests unchanged.
- Strict pinned OpenSpec validation and the physical-adapter policy guard
  passed. Only the new SQL Server module's zero-occurrence baseline entry
  was added; all 483 prior records and occurrences were preserved exactly.
  Full CI and independent review remain the draft-to-merge gate.

Log SHA-256: check
`678dfcc3c0653012f0d762e3322293ada2600d47b24a95dbe712f43feac713ef`,
offline ordinal DML test
`75490b2d7acba417b5bfb2618a48e07c6f36a71ed953adfd245d8ca473a77a38`,
File and CLI regression
`92c6c6ad0ccc05ec87801833553d8796497f8caf39b90cdff6b9e07cfa80b58a`.

The final owned target and temporary tree were resolved, checked for live
processes and links, cleaned and confirmed absent. `cargo clean` removed
35,570 files totalling 32.7 GiB; measured free E: space increased from
291.814 to 322.608 GiB. The compact cleanup receipt SHA-256 is
`6007deac40a67631f6ea2adc77109b6850bc17adf8748a524a84bdbdb60fb88f`.
The separate remaining EDS 8.5 qualification red control was also removed
and recorded in [EDS evidence](retained-eds-field-inverse-20261204.md).
