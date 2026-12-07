# Actual settled SQL metadata inventory without separators — #882

Candidate was built from clean `fa8a3b88d4a416be39681d8ed07bdd91eff28696`
using `cargo build --locked --profile iter --bin ibcmd-rs`. SHA-256
`a8e5e6e47ba3f89c0bb9f4e123fbc674056dd3085a38465823ada030398cb4c2`.
The prior build does not embed its commit. All candidate commands had an
empty PATH and exact requested platform, and used only the own protected
metadata reader through `infobase config data-separation list`.

| Backend | Profile | Active Config / ConfigSave | Result |
| --- | --- | --- | --- |
| MSSQL | 8.3.27.2214 | 11 / 0 before and after | exit 0, empty stdout |
| MSSQL | 8.5.1.1529 | 11 / 0 before and after | exit 0, empty stdout |
| PostgreSQL | 8.3.27.2214 | 7 / 0 before and after | exit 0, empty stdout and stderr |
| PostgreSQL | 8.5.1.1529 | 7 / 0 before and after | exit 0, empty stdout and stderr |

The SQL Server cells use existing exact-profile clean-room extension-lab
reference databases with a settled main configuration. Only `COUNT_BIG` of
the two configuration tables was independently read before and after; the
candidate used the checked transaction and did not publish changes. The two
PostgreSQL cells reuse the disposable, successfully resumed clean-room Enum
interruption captures in #884 without creating additional databases. Their
complete snapshot before and after the inventory command is identical
(Config 7, ConfigSave 0, Params 23, Files 4). The empty output SHA-256 is
`e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855`.

Two older historical coverage SQL Server targets could not be opened under
the authorized local login and were left untouched. A populated historical
PostgreSQL benchmark (2469/0 rows) also returned an empty inventory, but
its exact platform provenance was not independently established, so it is
excluded from the four-cell matrix.

These are nonempty *configuration metadata* controls with zero declared
separators. The four genuine populated File separator declarations remain
covered by `live-file-separator-inventory-20261206.md`; the corresponding
actual SQL positive cases and physical publication #910 remain open.
No tenant or application values were read or printed. No native executable.

Cleanup: no new SQL databases for this inventory, no configuration writes
or source trees. The #884 owner cleans its disposable restored images after
each run. The temporary duplicate of the sealed executable (83,966,464
bytes) was removed after the two PG checks and verified absent. The shared
own compile target is reused for the immediately following #831 test.
