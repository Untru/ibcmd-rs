# Held MSSQL metadata visibility — #890 / #891

Integration base `2d31080bbd6c111231a0c4d31ee4a465bef9d14f` already
contains the failing regression. The command

```text
cargo test --locked -p ibcmd-rs --lib dropin::generation_id::tests::held_mssql_metadata_rejects_masked_columns_before_payload --no-default-features
```

failed 0/1 with `masked storage admitted: ["Config", "ConfigSave"]`
on that exact base. A complete `COUNT_BIG` receipt alone does not prove the
column contents are unmasked. See the official
[sys.masked_columns catalog description](https://learn.microsoft.com/en-us/sql/relational-databases/system-catalog-views/sys-masked-columns-transact-sql)
and [metadata visibility](https://learn.microsoft.com/en-us/sql/relational-databases/security/metadata-visibility-configuration).

The own metadata-only reader now checks a separate count of declared masked
columns in exactly the same ordinary `dbo` relation set as its security
predicate count and physical table identity admission. Main, extension
registry and active extension graph scopes use the same catalog-visibility
predicate. It requires database VIEW DEFINITION and, where the permission
exists, VIEW SECURITY DEFINITION. The receipt must contain both exact zero
counts and is checked before the ordinary table locks and again with the
locks held. Any nonzero, negative, null, missing or conflicting receipt stops
before payload access; the read-only transaction still requires confirmed
rollback. No permission, security policy, masking setting, database contents
or native tool is changed.

The synthetic regression covers all three scopes, both masking admission
phases, and invalid count receipts. Query-shape tests assert both census
subqueries address exactly the fixed selected relation set and use the same
visibility rule. No live SQL test is claimed here.

Final local commands:

- `cargo test --locked -p ibcmd-rs --lib dropin::generation_id --no-default-features`: 7/7, including the formerly failing regression.
- `cargo test --locked -p ibcmd-rs --lib dropin::extension_query --no-default-features`: 2/2.
- `cargo test --locked -p ibcmd-rs --lib dropin::extension_save --no-default-features`: 6/6.
- `cargo fmt --all -- --check`, `cargo xtask affected --base 2d31080bbd6c111231a0c4d31ee4a465bef9d14f`, staged `git diff --check` and physical adapter policy guard: passed.

The full integration gate remains a separate check of the combined PR; no
policy allowance was introduced by this correction.
