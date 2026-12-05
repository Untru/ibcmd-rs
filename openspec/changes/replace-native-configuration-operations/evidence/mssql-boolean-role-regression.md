# Preserve MSSQL service flags after logical type retention

The independent component reviewer reproduced an existing root unit failure
on `69a11c65`: `ServiceScope` still required `SqlType::Binary(1)` directly,
although logical `L` now retains `SqlType::Boolean` until backend lowering.
This rejected extension data-separation use flags. Crate-only tests and a
root compile check did not cover this runtime condition.

The service-context check now compares `mssql_storage_type()`, preserving
the existing SQL Server representation and admission policy.

Failing first and passing verification used the same existing test:

```text
cargo test --locked -p ibcmd-rs --lib mssql_extension_restructure::tests::service_context_is_copied_and_guarded_without_nullable_default_guesses --no-default-features
```

Before: zero passed, one failed with `unmodeled extension data-separation
use flag`. After applying the exact one-line normalization change to the
reviewer's isolated `69a11c65` tree: one passed, zero failed. The remaining
root harness tests were filtered out. This is a regression check, not a
claim of complete extension or three-backend apply acceptance.
