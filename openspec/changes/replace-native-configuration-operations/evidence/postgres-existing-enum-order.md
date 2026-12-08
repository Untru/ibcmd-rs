# PostgreSQL retained EnumValue order

The failing-first test at `8473968fd7fd111791e697e412fac28ea63d965f`
created a disposable PostgreSQL database using the repository executable and
imported a generated three-value Enum. The next application refused the
retained permutation with `existing File structural route requires a declared
retained Catalog`.

The same public CLI roundtrip passed on Windows with Rust 1.95.0 at
`19fafd2a3a95026fc4475f3a94fa93e39bb141d9` and fixture pin
`a9209ae5d14e4cc687028b43e308e9672316fed2`. The test gives the executable an
empty PATH and uses two separate disposable PostgreSQL databases.

| Platform profile | Apply and export | Recover and reapply | Drift and addition refusal |
| --- | --- | --- | --- |
| 8.3.27.2214 | Passed | Passed | Passed |
| 8.5.1.1529 | Passed | Passed | Passed |

The test checks the three original reference identities in new ordinal order,
the exact exported XML, the original table OID and the untouched second Enum.
Recovery restores the complete held staged snapshot and previous ordinals. A
changed row refuses recovery, a repeated recovery refuses the restored stage,
and another application of the same stage succeeds. An added fourth value
stages successfully and refuses application without modifying the staged
snapshot or physical rows.

```text
cargo test --locked -p ibcmd-rs --test integration --no-default-features -- --ignored --nocapture --exact postgres_retained_enum::own_postgres_retained_enum_permutation_roundtrip
cargo test --locked -p ibcmd-rs --test integration --no-default-features -- --exact file_infobase::own_file_existing_enum_value_order_roundtrip
cargo test --locked -p ibcmd-config-apply --lib -- --test-threads=2
```

The live command uses `IBCMD_RS_PG_TEST_SERVER`, `IBCMD_RS_PG_TEST_USER` and
`IBCMD_RS_PG_TEST_PASSWORD` for an authorized loopback PostgreSQL test service.
It drops each test database after its case and verifies catalog absence. The
runner checks that its temporary directory is empty and removes it.

The existing File permutation and addition regression passed on both profiles.
The config-apply library passed 277 tests and the physical-adapter policy
accepted the single new inventory entry with zero occurrences.
