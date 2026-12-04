# Role assigned-user frontier and platform-free SQL runner (2026-12-04)

This checkpoint does not admit a nonempty user-security census. It records
the attempted legitimate synthetic-user setup, the already obtained historical
File references, and a new own-only SQL verification lane. It does not close
the assigned-user or full #817 acceptance criteria.

## Assigned-user scope remains open

On a newly created disposable clean-room 8.3.27.2214 File database, the
registered `V83.COMConnector` identified the exact installed build. The
ordinary documented `Connect` call on that owned database refused with
`Внешнее соединение не разрешено для указанного пользователя 1С:Предприятия`
before any user creation. No user rows, credentials or authorization settings
were changed, and the refusal was not worked around. The installed registered
`V85.COMConnector` was 8.5.4.2072 rather than 8.5.1.1529; substituting it would
not establish an exact-build result. A populated-security transition therefore
still needs independently provisioned disposable synthetic users through a
supported authorized mechanism on each exact platform.

The setup refusal receipt is
`role-assigned-native-20261204-8f6c48a6e799/8.3.27.2214/manifest.json`,
SHA-256 `0a607c25672e5dda9e9398ee690c61e8d0a537cde617253078fbacbad95ec21c`.
The unchanged failing connection stderr SHA-256 is
`bd4f224473e90dc02f4445d08a997f1b9c54045365f81194bfd030dd664fffb6`.
No populated-user fixture or credential material is included in the repository.

## Frozen historical native File references

Before the change to an own-only source-I/O workflow, the compact native
Role matrix produced eight complete 8.3.27.2214 and two complete 8.5.1.1529
same-stage references. These are historical measurements, not instructions
to repeat native imports or exports. The native worker was stopped as soon
as the policy changed, with the incomplete 8.5.1.1529 `remove-default` case
explicitly excluded. No additional native Rights-only or native SQL run was
started. The incomplete outer manifest was preserved:
`native-existing-role-lifecycle-49c405fc4af74f2fa322287420bc60e7/manifest.json`,
SHA-256 `c77cbaaac8dd3f441a0c39299742dec57828d9772e8d917deb95d24eed4b909e`.

The completed 27 controls cover add-rights, rename-rights, remove-default,
clear-default, set-default, rename-default, remove-rights-body and
add-body-to-retained-role. The completed 85 controls cover add-rights and
rename-rights. All ten native references had no source semantic difference
outside the controlled delta and no repeat service/data/schema difference.
Each generated database is approximately 4 MB, not a typical configuration.

The sealed candidate was built from clean commit
`7d439c20393f22e94d498aa27a89f2e7b475d37e` (`dirty=false`), executable
SHA-256 `55f44ecf8c537eeff0648aa01ce14312d9ef458b0b59b07745e40b43b2770c1e`.
Replaying copies of all ten completed historical stages with empty PATH and
only ibcmd-rs yielded ten safe refusals, each preserving the staged File
image byte-for-byte. The two immutable replay manifests are under the owned
Role lab directory:

| Selected exact build | Completed cases | Manifest SHA-256 |
|---|---:|---|
| 8.3.27.2214 | 8 | `1032ed7b77d099bfb1a3345316d94de17480d077e96494843505e040f595a5cd` |
| 8.5.1.1529 | 2 | `cfae0c1582a2075cd100b5ba06946ac1566fa85731cb6687d2703b32738ff9fc` |

The refusal is not an assigned-user result. The historical native re-import
also changed the raw owned managed form bodies of the generated `CovTemplate`
Catalog and Document (`dbba0.0` and `dbba1.0`). Both form XML files were
byte-identical before and after all ten cases. Their paired raw-body update
was identical across the eight 27 transitions and across the two 85
transitions within their respective profile, and added the same schema-known
form item type identity `02023637-7868-4a5f-8576-835a76e0c9ba`. The measured
Role changes themselves are independent of that native form normalization.
The root-registry projection's "unrelated stored row changed" refusal is
intentionally retained; a future mixed form normalization rule needs its own
exact typed proof, not a Role exception.

## Own-only SQL verification driver

`tools/own-retained-registry-sql.py` verifies generated Role or CommonForm
SQL transitions using only the sealed ibcmd-rs for source export/import,
creation and apply. It does not call native executables, native stage
cloning, Designer or EDT. It validates the exact candidate file digest and
`build-info` commit and dirty flag, checks the frozen source/file witnesses,
and uses the historical harness's ordinary configured SQL authentication and
owned database guards. The allowed executable paths are restricted to the
candidate and the exact administrative/census tools. It requires the F
laboratory reserve and explicit confirmation before any DB creation.

The old authored fixture XML intentionally includes noncanonical redundant
properties. Strict PostgreSQL import correctly refused the original source
trees without writing ConfigSave. The driver therefore exports a disposable,
byte-identical copy of each frozen File seed with **ibcmd-rs**, verifies that
the original and copy were unchanged, and imports the resulting canonical
seed into the owned SQL database with verification enabled. The edit then
changes only the controlled Role or CommonForm paths in the own SQL export.
No `--no-verify` option is used. The full import/apply/export and inverse
cycle checks source, DBNames, inflated registry or three CommonForm caches,
all data rows and table definitions, stage-only preparation, raw repeat,
and the four user and four extension relation censuses. Failed apply checks
the captured preimage before cleanup; its receipt is not classified as a
successful roundtrip.

For example, with the local sealed candidate and its exact recorded identity:

```text
python -B tools/own-retained-registry-sql.py --matrix roles --case add-rights \
  --binary <candidate> --commit <commit> --binary-sha256 <sha256> \
  --execute --confirm-owned-targets
```

Examples with `--matrix common-forms` and no `--execute` only validate the
selected frozen controls, candidate and space estimate. They write no DBs.

The first attempted four-pair run uncovered a pre-initialization MSSQL
custody bug in the historical `inspect` helper (it queried Config before
creation), and the noncanonical PostgreSQL seed input above. The two owned
pristine SQL Server databases were independently checked for exactly their
two physical files, zero user tables and zero sessions, then dropped and
absence verified. The PostgreSQL disposable bases were dropped by the guard.
Receipt `own-retained-registry-sql-e27cf9378ff245888d4ad1298a1703f3/manifest.json`,
SHA-256 `73f2261e7fa39aafedd4e7c2790e322fdccc6e9866911d7732154b367c966547`.

The corrected canonical-source/custody four-pair run used the same sealed
candidate. Receipt `own-retained-registry-sql-5a0beb8572d049adb1e59f9026befd4b/manifest.json`,
SHA-256 `30e6fd42b14f879208fc1d474bf47bab6bde29c5076e7a64cddf914a265f7522`:

| Backend / exact profile | Own add-rights roundtrip result |
|---|---|
| PostgreSQL 8.3.27.2214 | Passed: forward readback, reverse exact XML/inflated Role registry/DBNames, stage empty, repeated raw rows unchanged, schema and nonservice data unchanged |
| MSSQL 8.3.27.2214 | Baseline import/apply and edit import succeeded; apply refused SQL error 2714, duplicate temporary snapshot table in the composed publication guard |
| PostgreSQL 8.5.1.1529 | Baseline import succeeded; baseline apply refused strict persistent catalog lock contention (`55P03`); lock protocol was not weakened |
| MSSQL 8.5.1.1529 | Baseline import/apply and edit import succeeded; existing-registry-leaf exact-build capability refused as not declared |

All four owned DBs were dropped and their absence independently verified.
Only the PostgreSQL 27 result is a complete logical own roundtrip; this is
not a new native parity result, and the other three outcomes remain explicit
frontiers. No capability declarations or security guards have changed.

After coordinating exclusive access to the disposable PostgreSQL cluster,
the 8.5.1.1529 add-rights case was repeated with the same sealed executable
and strengthened refusal-census driver. It passed the complete own-only
cycle, including exact reverse XML, inflated Role registry, DBNames,
nonservice data, table definitions, empty user/extension censuses and raw
repeat. The owned database was dropped and its absence verified. Receipt
`own-retained-registry-sql-f96e1dca4cbd4399b8c8bddbc880f840/manifest.json`,
SHA-256 `f156954e37e659f3f90ab5b41ca9b806e40c5d757f117a8cc118c808d2723406`.
The prior `55P03` refusal was lock contention, not a reason to weaken the
catalog lock protocol. Both PostgreSQL exact profiles therefore now have
an actual complete add-rights own roundtrip.

## SQL Server composed preimage guard correction

The SQL Server 27 error 2714 is caused by composing the selected Help/SI
preimages with the complete root-registry snapshot guard in one publication
batch. Both independently created `#ibcmd817_snapshot_Config` (and the
same other table names). SQL Server parses all CREATE statements in the
batch before executing their intervening DROPs. The existing guards
therefore refused before publication despite sound individual preimages.

The permanent unit regression
`snapshot::mssql::tests::composed_full_and_selected_guards_have_unique_temp_tables`
first failed with 12 CREATE statements and only 8 distinct names. The fix
separates the full snapshot namespace from each typed selected scope
(ordinary Help inputs, structural SI epoch, nonordinary Template, mobile
epoch), for both the selected-name and expected-digest temporary tables.
It preserves each count, exact physical header and payload hash, EXCEPT
comparison, lock and transaction boundary. The expanded regression composes
all four selected scopes with the full snapshot and requires 36 distinct
CREATE identities.

The targeted regression passed, followed by the full
`cargo test --locked -p ibcmd-config-apply --lib --no-default-features`
(365 passed, 0 failed, 15 existing ignores). The physical-adapter policy
guard passed without changing its baseline. The actual corrected MSSQL 27
roundtrip was then replayed with the clean integrated candidate
`482c486f10cb6c0d52173d82e68c20d4108ff11f` (build-info `dirty=false`),
SHA-256 `2f270c294c4f087e372880da2e62483cc2ddc0b7122d4544f9fc9a964ed939e0`.
The full actual MSSQL 8.3.27.2214 add-rights own cycle passed: create,
canonical seed import/apply, controlled edit import/apply, export, repeat
and reverse import/apply/export. Reverse canonical XML, inflated Role
registry and DBNames were exact; all application data and physical table
definitions remained unchanged, all security/extension relation censuses
stayed empty, and ConfigSave was consumed. The disposable database was
dropped and absence verified. Receipt
`own-retained-registry-sql-e14fbe7e4d4b450f9e730e075d8ea217/manifest.json`,
SHA-256 `d35e9185e9d65ba9aea2caf116d43b87ac206c6ad1736a47b95a98721049ab68`.
This proves the SQL batch-name correction on an actual backend, not only
generated SQL text. Clippy for all `ibcmd-config-apply` targets passed.

The same sealed executable independently ran the 8.5.1.1529 MSSQL
negative control. Initial own create/import/apply and the edit import
succeeded; the edit apply refused the explicit undeclared
`mssql.config.apply.existing-registry-leaf` capability. The complete
post-refusal SQL census matched the prepared stage exactly: every table
definition, every row and all service payloads were unchanged. The owned
database was then dropped and its absence verified. Receipt
`own-retained-registry-sql-7f6ff1e7f799449a9cf280bbc43f3c54/manifest.json`,
SHA-256 `819ce93603a665e195394a987de9604fdc9f09b3236e03ff3ab67733ab43857a`.
The existing profile evidence explicitly requires a native SQL same-stage
comparison for that capability; no corresponding complete historical
1529 MSSQL Role/registry stage was found. The own File/PostgreSQL results
are not a substitute for that backend's evidence, so neither the profile
capability nor the assigned-user guard was changed.
