# MSSQL bounded first executor — #872, 2026-12-06

Base `1e539c6a1bb31e4061c131acb820209ffe920e3f`.
This increment addresses only ordinary complete first publication using the
reviewed shared plan. Existing S1, dynamic and extension-write paths do not
inherit its initial-only admissions. Exact 8.5.1.1529 gains first publication
only, with independently retained historical measurements; 8.3.27.2214 and
8.5.1.1150 retain their earlier existing-build capabilities.

## Failing-first and scoped regression evidence

Commit `926e7a51c` added a synthetic route test before importing the first
executor. It failed when an empty active Config fell into existing-generation
planning (`unexpected non-first planning read: ... Config s WHERE EXISTS`).
The succeeding implementation uses the portable plan without constructing a
fake active generation. Additional pure tests verify exact staged inventory,
8.5.1.1529 first-only admission and no-stage no-op, source drift, full rehearsal
postconditions, changed-preimage completeness and non-overwrite. Recovery
bytes exclude unrelated preserved rows; no destructive post-commit inverse
is emitted.

Independent review identified two physical-admission gaps. The corrections
`136af4689` and `29dab4496` validate the six schema/registry tables against
the exact traced DDL in `docs/apply/evidence/native-create-8.3.27/ddl-ru_RU.sql`.
The preflight and locked pre/post checks share the same 34-column and nine-key
signatures. Tests reject unknown, missing, wrong-width/type/nullability,
computed/generated/identity fields, unexpected aliases and missing/wrong
registry keys. Catalog IDs and actual definitions remain separately bound
under locks. No new physical-adapter policy allowances were added: only the
two new production files were registered with empty occurrence lists.

On `29dab44963c2964b91a98b338334a0b419d3929b`:

| Command | Result |
|---|---|
| `cargo test --locked --offline -p ibcmd-config-apply --lib` | 223 passed |
| `cargo test --locked --offline -p ibcmd-mssql-live --lib` | 159 passed, 1 ignored |
| `cargo test --locked --offline -p ibcmd-platform-spec --lib` | 20 passed |
| `cargo build --locked --offline --no-default-features --bin ibcmd-rs` | passed; pre-existing root warnings |

The subsequent one-line correction `bcc29b190` removes a SQL null-column
display sentinel (which looked like an XML tag to the policy scanner).
A missing key still produces a signature that cannot match the exact
measured key set. This does not grant a policy allowance.

On `bcc29b190ae993cb2d28187ce8752144337b5505`:

| Check | Result |
|---|---|
| `cargo test --locked --offline -p ibcmd-config-apply --lib` | 223 passed again |
| `cargo clippy --locked --offline -p ibcmd-config-apply -p ibcmd-mssql-live --all-targets --no-deps -- -D warnings` | passed |
| `cargo fmt --all --check` | passed |
| physical-adapter policy and self-test | passed; exactly two empty new-file registry entries |
| `npx --offline --yes @fission-ai/openspec@1.6.0 validate replace-native-configuration-operations --strict --no-interactive` | passed |

All explicitly owned test, build and validation temporary directories
were removed as their process completed. An initial unpinned npm invocation
failed version resolution; its exact 3,639-byte diagnostic log was removed
and verified absent. The successful pinned validation used an owned F:
temporary root instead.

## Current live boundary and resource ledger

The candidate `29dab4496` was built on its exact clean source tree and sealed
to SHA-256
`f9e956ab4d82af1fcc042b34a1484d169efb29cefed1046f1148ac7affcf2df3`.
Only a four-file generated ordinary 8.3.27 fixture was prepared. The two
metadata object descriptors come from the pinned synthetic coverage corpus;
no application configuration was copied.

The disposable name `ibcmd_rs_872_27_6c4182fa` was checked absent, created
using local integrated SQL authentication with its two owned data files on
F, and handed to the sealed candidate for initialization. Default candidate
TLS validation refused the local issuer (`UnknownIssuer`) before any
configuration writes. No trust-store, permission, identity, licensing,
authentication or other security changes were made. This is a blocked
live run, not a success. The 8.5.1.1529 counterpart
`ibcmd_rs_872_85_6c4182fb` was not started with the same unvalidated trust
condition.

After the failed attempt the database session count was zero. The exact
physical file ownership was checked, then the disposable database was
dropped; both the database and its MDF/LDF were verified absent. The owned
lab root `F:/ibcmd-872-mssql-lab-6c4182fa` (20,322 remaining scratch bytes)
was removed and verified absent. F free before and after the cycle:
248,718,618,624 and 248,688,787,456 bytes (concurrent unrelated work may
change disk free space).

No live parity or post-commit restoration is claimed on the current
candidate. Both target-profile live acceptance, complete configuration
cohorts, and the separately proved post-commit inverse remain open.
