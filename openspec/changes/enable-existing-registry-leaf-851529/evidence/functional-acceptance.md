# Exact 8.5.1.1529 MSSQL registry-leaf functional acceptance

The historical independent evidence is retained in:

- `../../replace-native-configuration-operations/evidence/initial-mssql-851529-20261203.md` (exact native SQL physical initial/storage fingerprints and own first lifecycle).
- `../../replace-native-configuration-operations/evidence/retained-registry-sql-projection-20261204.md` (complete shared graph and MSSQL/PG transaction proof).
- `../../replace-native-configuration-operations/evidence/existing-role-lifecycle-publication-20261204.md` (generated native File controls and own File lifecycle).
- `../../replace-native-configuration-operations/evidence/existing-role-assigned-user-20261204.md` (both own PG profiles, actual MSSQL 27 and exact unchanged 1529 negative control).

In the pre-admission sealed candidate `482c486f10cb6c0d52173d82e68c20d4108ff11f`,
the 1529 MSSQL baseline and own edit import succeeded, but the existing
registry-leaf apply refused the undeclared capability. The complete post-
refusal database census matched the prepared stage exactly. Immutable receipt
`own-retained-registry-sql-7f6ff1e7f799449a9cf280bbc43f3c54/manifest.json`,
SHA-256 `819ce93603a665e195394a987de9604fdc9f09b3236e03ff3ab67733ab43857a`.

The exact-profile unit regression first failed with the same precise
undeclared-capability error. After adding only the independent 1529 JSON
capability, `cargo test --locked -p ibcmd-mssql-live --lib --no-default-features`
passed 159 tests, 0 failed, one existing ignore. The regression also checks
the absent capability on 1989, 2214 and 1150 and the still absent generic
1529 apply/other unmeasured capabilities. The existing storage fingerprints
and production preimage/planner/executor code are unchanged.

## Own-only exact 1529 acceptance

The clean provisional candidate `c05708d6714bbc826a99cc52fc42188c53a69921`,
SHA-256 `4adf5ac096b5fd4d0136d32d68b79a0cebf69f3efab863a3470e9256d440fff4`,
completed four actual compact generated SQL Role lifecycles with exact
`--platform=8.5.1.1529`, own create, import/apply/export, forward and inverse,
and repeated apply. Each complete physical table/schema census preserved
application rows, DBNames and empty security/extension state; both forward
and inverse drained ConfigSave, the inverse restored the original canonical
XML and registry plaintext, and repeat made no row changes. Each run dropped
only its exact owned F-laboratory database and verified absence. No native
source operation or platform executable ran.

| Case | Result | Immutable case receipt SHA-256 |
| --- | --- | --- |
| Add Role with Rights/default | PASS | `c697d38422ffdc93454f7b754de3f6e150a8ed892e0bfb4cf09ac8a470d7558b` |
| Remove Role with default | PASS | `d093cc42c5e56325a6797680901743e9da3d8a8e8b2ac116f5dbe3d0958214fd` |
| Rename retained Role with default | PASS | `95cd2d70127989d952583036caca4a1d18646965fe5f0dca090f33514fde9cfa` |
| Clear default reference | PASS | `7feacd322bd754b955fce131079dff056a559c32d8d32147c7dedfd15d304bc6` |
| Retained Rights-only edit | PASS after typed dispatch correction and exact frozen-witness verification below | `177cabeed4d97b84d97ad51d3bbfd42235ebe1b634cca30c75a842e316b9fdc7` |

The first actual positive run's index is
`own-retained-registry-sql-6972ccbff14f43718509f720718b8673/manifest.json`,
SHA-256 `88913046535db2e37ae93b3ac18951906e38af840a8fe748cad98786e72047c1`.
The next index is `own-retained-registry-sql-8c1688bf3ef64e728c807c04279ab36b/manifest.json`,
SHA-256 `e0237c2e54f2a41ff20d35d54bda7865b3fb6a3532da418469aa4d6b689d6507`;
it preserves the initial rights-only typed refusal and complete unchanged
preimage rather than replacing failed evidence.

### Actual stale-plan control

The add-rights run generated a target-bound guarded dry-run script, first
verified the dry-run left the database unchanged, staged an alternate Role
comment with own import, and executed the original exact script on the same
owned database. The executor refused with SQL error **57303, ConfigSave
changed since the plan was made**. Complete physical rows, service payloads
and catalog were unchanged from the alternate prepared stage. The runner
restored the intended source through own import and completed the normal
forward/repeat/inverse lifecycle. Captured guard SHA-256
`5d4e6cf45017b3f333818a135f7e01bbc39af5ac47a78c97f26b365661234c61`.
Neither an authentication override nor an unverified-role switch was used.

### Exact Rights-only correction and independent read-only witness

The first rights-only trial reached the unrelated Help route. Commit
`049027e50ecfd81e5ac4ced2089f273262f41a94` selects the complete retained Role
graph/body/security projection instead; see
`../../replace-native-configuration-operations/evidence/existing-role-retained-rights-dispatch-20261204.md`.
The clean corrected sealed binary is
`636150736b741433caea1135589c11d8f1f6f883`, SHA-256
`335501e189f63b644bed4b56822ddefe6b24d90d3e65671f21675d28595aff58`.
Its actual own-only SQL trial completed every forward, repeat, inverse,
readback, and cleanup command with exit 0; application schema and every
non-service table were unchanged, registry and DBNames stayed exact, and
the only changed effective Config rows were the measured Rights body and
versions. `siVersions` and `mobileVersions.dat` changed only as epoch rows.

The original receipt's strict comparison of authored Rights.xml against the
export remained false: the fixture intentionally authors sole unrestricted
`View=false` on a direct Catalog Attribute and StandardAttribute Ref. The
independent historical native control of this exact source proves each
requires the dependent `Edit=false` pair, and the actual canonical export
orders objects by their stored identities. See
`../../replace-native-configuration-operations/evidence/existing-role-source-intake-20261203.md`.
Do not discard other rights, conditions, templates, or values from this
comparison. The fixed harness accepts **only** the exact hash-bound donor
authoring and complete native stored plaintext and the independently sealed
canonical export, with no general normalization. The measured native
donor readback SHA-256 is
`ebf7e382ae3e1c786df62b10da046908c3b003b75233c4b9389528560fb59a7a`.

- Native, own staged and own applied Rights plaintext are byte-identical
  754 bytes, SHA-256 `6dad8c081f5fc598a4a1f71a2f6d3deaae55a7d4e83296fdf0410b2660a80bfb`.
- Actual canonical own export exactly matches the prior own export of the
  frozen native stored body, SHA-256 `216f9bf6e9b239300c603913bfd5618b45f509bd65222c85646f386f530827af`.
- Before and reversed Rights bodies are byte-identical 184 bytes,
  SHA-256 `723254925714d2d08a1df79db3233dfbe4e6e55f45eef546f96790d2ecbdf871`.

The immutable failed-original-comparator index
`own-retained-registry-sql-acab7758dd6441728b64995125950494/manifest.json`,
SHA-256 `2f9f310fa26a0e6c9be9a229839526f09b214d2469e24fb1a17fb840259bc441`,
and its case receipt were not modified. Read-only
`tools/verify-own-role-rights-receipt.py` recomputed every stored snapshot
hash, phase delta, complete empty security/extension census, stage drain,
inverse/repeat, frozen donor custody, exact native plaintext/canonical output
and original difference. The new independent successful attestation is
`role-rights-measured-rescore-636150-20261204.json`, SHA-256
`d17973495e490e638be3e5e99f71ae39808d092c6c756cd6e0d19602d012190d`.
It records `original_success=false`, `success=true`,
`immutable_receipts_unchanged=true`, `sql_invocations=0`,
`native_invocations=0`. There was no new database mutation to change a failed
verdict. An in-memory negative control replaced one effective `ГДЕ ИСТИНА`
condition with `ГДЕ ЛОЖЬ` in a well-formed recompressed captured body;
the exact witness rejected it. An added unrelated export difference was
also rejected. Neither test writes a receipt or database.

## Local gates and admission boundary

- Exact profile unit gate: 159 passed, 0 failed, one existing ignore.
- Both-profile retained Rights and ordinary cache/state regressions: 2/2.
- Full affected `ibcmd-config-apply` unit suite on corrected candidate:
  372 passed, 0 failed, 15 existing ignores.
- Physical-adapter policy guard passed with unchanged baseline. Isolated
  earlier integration clippy reported two pre-existing `nonminimal_bool`
  warnings in unrelated check/owned-form code; these are fixed in the
  integration branch. The final integrated PR gate must still run.
- All five exact-build SQL Role control cases have positive guarded actual
  own functional evidence (the fifth with independent read-only re-score).

This establishes the exact 8.5.1.1529 registry-leaf capability under its
existing typed guards, including the retained Role body path. It does not
establish a fresh native same-stage SQL parity witness, arbitrary family or
profile admission, or assigned-user/extension runtime support. Every other
typed service scope still needs its own applicable publication proof.
