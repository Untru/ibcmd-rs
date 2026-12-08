# Existing File Enum value order (#817)

The test reuses the public Coverage Enum and three authored value identities
from the [historical File experiment](https://github.com/Untru/ibcmd-rs/blob/54d8345284bfa83bf9df93f2a70d53099ee35891/openspec/changes/replace-native-configuration-operations/evidence/existing-enum-order-20261204.md)
and the reopened backup check from
[e17bc9929](https://github.com/Untru/ibcmd-rs/commit/e17bc9929e4d65c4d3bd95bc27fcb7c77ca38a0c).
The current repository keeps the 1c-fixtures pin
`a9209ae5d14e4cc687028b43e308e9672316fed2`.

Run the public File command cycle on both exact platforms with the
integration test:

```text
cargo test --locked -p ibcmd-rs --test integration --no-default-features file_infobase::own_file_existing_enum_value_order_roundtrip
```

The test failed at base `001db85ac91a1157e5709292eedb4bb6971a0bd6` before
production changes. The first create, import, apply and export completed.
Retained import refused at source readback with
`the compiler does not write these faithfully yet ... Enums/CovTemplate.xml`.
Test log SHA-256
`0e304f73262d871ce1b578b3f6520add5f9c4bc199e87b26bae65539ee829618`.
A direct own CLI replay on the production-equivalent base Windows artifact
observed the same refusal separately on 8.3.27.2214 and 8.5.1.1529.

The implementation passed the test on both exact platforms with native
tools excluded from PATH. The test checks canonical source, stable metadata
identity, generated reference and ordinal pairs, physical indexes,
Registry/XDTO, DBNames and unrelated application tables. A wrong existing
ordinal is refused before replacement. The exact previous staged file
reopens and reapplies. Applying the inverse returns the original source
and generated rows and a settled repeat preserves the whole file.
Passing log SHA-256
`91f55906a7969f8adc51b628d72019b09f1c3a14af9a1e992ce6eb087b2ef7aa`.

Disposable database, backup and exported source trees were removed after
each case. Both the failing and successful test parents were verified
absent. Passing cleanup receipt SHA-256
`9f6fa8cf71f39868e1fd954ac414e7e664edfca0bb05f93465916c5cf16f90a5`.

This check completes the isolated existing File Enum permutation.
PostgreSQL and MSSQL publication and recovery, membership changes and
additional mixed stages have separate acceptance.
