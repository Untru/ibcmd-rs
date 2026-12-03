# Existing Role lifecycle publication (intermediate scope, 2026-12-04)

The existing-role source intake and complete registry projection were
already implemented, but the actual apply still refused Role membership,
optional Rights insertion/removal and DefaultRoles updates. The permanent
File integration test
`file_infobase::default_role_source_stage_clears_the_pair_and_removes_the_bound_role`
was extended to perform real apply and reverse apply. It was red before
this admission with `shared S1 admission refused ... S1:
configuration-outside-s1: Configuration: Properties/DefaultRoles/Item:
removed (a property no rule covers)`. On implementation it passed on
8.3.27.2214 and 8.5.1.1529: the exact Role and Rights logical identities
were removed, the default pair was cleared, the exact projected registry
was installed, and the original registry and Rights payload were restored
on reversing the stage. Application rows remained unchanged.

## Complete source and physical binding

The shared planner binds only the specific checked Role graph delta:
membership, descriptor identity/name, optional Rights state, and ordered
default-reference changes. It verifies the complete old and new descriptor
and Rights graph, exact versions/deletion census, the Configuration shell,
and any co-published registry-only leaf. It cannot consume an unrelated
root, runtime or data-schema change.

For this intermediate no-assigned-user transition, the storage adapters
require the actual four user-security relation identities, ordered columns
and zero row counts under their publication locks. The identities match
the frozen native File controls and the SQL Server/PostgreSQL creation DDL
in `docs/apply/evidence/native-create-8.3.27/`. Missing/unread/nonempty
relations are not proof of absence. File and PostgreSQL derive facts from
their locked physical census; SQL Server revalidates its complete Config
snapshot and locks/rechecks the security relations in the publication
transaction. There is no direct user-security row mutation.

The SQL Server ordinary route supplies only exact proved role-owner and
Rights row identities to its gate; the selected retained-only Rights reader
is superseded only for that fully bound route. Its removal census now
separately counts all physical parts and distinct logical row names.
The default-role checker exception is the named typed property of the
specific root, not a general exception for Configuration changes.

## Checks

- `cargo test --locked -p ibcmd-config-apply --lib
  role_lifecycle_binds_sql_and_shared_plan_without_security_data_writes
  --no-default-features`: 1 passed, exercising 8 directed transitions per
  profile (first Role and Rights addition, complete removal, optional body
  addition/removal, default-only set/clear and joint first/last default
  membership). The SQL Server bound plan and shared PostgreSQL plan
  agree on each projected registry. Missing or occupied security census
  is rejected in each case; schema is unchanged.
- `cargo test --locked -p ibcmd-config-apply --no-default-features`:
  all 361 unit tests and enabled integration tests passed; the existing
  explicitly owned native/live SQL cases remained opt-in.
- `cargo clippy --locked -p ibcmd-config-apply -p ibcmd-metadata-model
  --all-targets -- -D warnings`: passed.
- Physical-adapter policy guard passed with its unchanged baseline;
  strict OpenSpec validation passed.
- The immutable Role controls (30 isolated authored transitions, both
  exact profiles) were checked by the replay driver in read-only mode.

This is a real intermediate step, not complete #817 acceptance. Native
same-stage publication and live PostgreSQL/MSSQL execution, the independent
assigned-user deletion/rename/default/security transition, mixed runtime
families, and full source/CF/EDT lifecycle evidence remain open. The
MSSQL exact-build capability gates are unchanged; a synthetic planner test
does not certify an unmeasured SQL backend profile.
