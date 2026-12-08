# Retained Catalog change on SQL Server 8.5.1.1529

The archived [exact-build publication](https://github.com/Untru/ibcmd-rs/commit/24ad63dc92303be1a1f66e0ac45362da4853c95d)
used Fld54 in the measured existing Catalog ledger. On the reproduced
current baseline, `ibcmd-rs` initialized, imported, published and exported
the starting Catalog. Staging a string field succeeded and existing apply
refused it with `metadata descriptor changes require a typed service transition`.

The Windows CLI at `a034cc10a366` used the exact 8.5.1.1529 profile against
two disposable databases with `en_US` and `ru_RU` collations. The binary
SHA-256 was `30db6f7127a42f7be1abb8fc17e57159fb96ad7fcbf0492f39a37c9b55db6985`.
Each case ran with empty PATH. The loopback SQL container placed its data
and log files in the disposable scope before `infobase create` initialized it.

| Check | en_US | ru_RU |
| --- | --- | --- |
| Comment import, apply and byte-exact export | Pass | Pass |
| Comment retains layout and both records | Pass | Pass |
| Add one own variable-string attribute | Reference53 / Fld54 | Reference53 / Fld54 |
| Exact exported sources and original application values | Pass | Pass |
| Empty new value | Both records | Both records |
| SQL Server verifies the staged preimage backup | Pass | Pass |
| Settled repeat preserves column inventory | Pass | Pass |
| CodeLength edit refused with identical Config/ConfigSave, columns and original values | Pass | Pass |
| Database, data/log files and disposable scope removed | Verified | Verified |

Six focused Rust tests covered the exact admission, header digest, raw
descriptor parts, prior first-stage refusal and guard placement before
publication. The final held-row digest covers file names, part numbers,
size, attributes, timestamps and payload hashes of the original whole stage
and the replaced active rows. Its SQL check runs under the write lock. An
empty extension registry and absence of registration relations are checked
again before publication.
