# SQL Server source overlay: omitted retained managed Form body (#817)

The integrated `3b7667df94b45f2d60316e2dfd77c1e6f51772b4` combined
seven-family 8.3.27.2214 live source roundtrip refused its fifth stage,
body omission, before writing ConfigSave. The aggregate receipt SHA-256
is `1f65eae0459d1204780e5594147bdc27c4caf982d81a5db8f9c6597ca619bac0`
and the case receipt is
`d7d874aa37470fe10e053e01cf09bbf57ad85416f23311018c3b8550d30d9c22`.
Four preceding states passed, all seven omitted bodies remained in the
target's hypothetical export, and the disposable SQL database was
dropped with independently verified absence. Native source invocations: 0.

A permanent source-stage unit regression on `37102a728` reproduced the
same missing route: the previous omission planner returned an empty set
where the one retained Form `.0` body row was expected. The new route
requires the old parent and Form UUIDs, owner declaration and managed type
from the actual target export sink, and matches them against the hashed
source descriptors. Replacement binaries, a remaining module or form
item, renamed/moved/replaced descriptors, unsupported owners, and partial
imports cannot authorize this body deletion. The exact retained parent,
descriptor and body version entries must each exist once; only the body
entry goes from `versions` and into `deleted`. Staging the same body at
once is refused. All source output still passes the existing strict
post-stage export comparison before ConfigSave publication.

Targeted offline proof:

```text
cargo test --locked -p ibcmd-rs --lib mssql::delta_stage::tests:: --no-default-features
cargo test --locked -p ibcmd-rs --lib mssql::stage_guard::tests:: --no-default-features
cargo test --locked -p ibcmd-rs --lib mssql::override_stage::tests:: --no-default-features
```

The 12 delta tests include the admitted parent-family cohort for both
XML dialects, prior identity/type/membership challenges, all body
companions, source hash drift and no-omission controls. The 38 strict
guard tests include a target-export identity capture independent of the
new descriptor's UUID. The 12 override tests require exact version
cardinality, original spelling and retention of owner/descriptor rows.
All 62 pass. The new live combined 27/1529 SQL replay remains a separate
acceptance gate; an offline planner success alone is not live parity.
