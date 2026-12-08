# File lifecycle of a retained Report's primary composition schema

The File test changes exactly the Report descriptor, its owned Template
descriptor and the matching Schema body in an ibcmd-rs source export.
It imports the resulting tree and applies the staged change with only
the candidate executable on both measured platform profiles.

| Platform profile | Nil to one schema | One schema to nil | Additional Report comment edit |
| --- | --- | --- | --- |
| 8.3.27.2214 | Passed | Passed | Refused, stage and backup unchanged |
| 8.5.1.1529 | Passed | Passed | Refused, stage and backup unchanged |

Both positive directions compare the complete inflated Registry and
HelpProps payloads with the independent held target. All unrelated
configuration rows preserve their physical headers and bytes. The
typed application rows, table layouts and index checks match the held
prior stage. The successful File replacement preserves that exact stage
as its backup, replay from a disposable copy of the backup reproduces
the export, and a subsequent apply with empty ConfigSave is a byte no-op.

The 8.5.1.1529 fixture uses the English configuration script variant.
The compiler uses the same namespaced standard-parameter renderer as the
exporter for the complete readback check of that variant. Unknown values
and user-defined parameters still require a complete roundtrip.

Four SHA-bound compact controls are verified before copying. To replay,
set `IBCMD_TEST_RETAINED_REPORT_SCHEMA_ORACLES` to their archive root
and use a dedicated disposable test directory.

```text
cargo test --locked -p ibcmd-rs --test integration --no-default-features file_retained_report_ -- --ignored --nocapture --test-threads=1
```
