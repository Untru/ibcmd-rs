# Retained SQL Server Enum permutation evidence

The small fixture contains one retained enumeration and three value UUIDs. A separate application table contains one control record. The exact fixture pin is `a9209ae5d14e4cc687028b43e308e9672316fed2`. All configuration source operations run with the tested `ibcmd-rs` executable and an empty `PATH`.

The clean control at `1b7f4a5fd87407d4e20473e70aa9dc399d29b8d5` refuses publication on both builds. The SQL Server row census and the configuration, service and table identity observations remain unchanged.

The candidate at `d4b50a2099e040aae29e5a685a76201b3c03aa2c` passed both builds with binary SHA-256 `4402e84aaa6553697822146e43416d4f91b988e8e6504d2bc4e8d25edf9f027e`. The run creates an empty SQL Server infobase, stages and applies the initial enumeration, and exports and reimports the modified descriptor. It verifies the following properties.

- Rehearsal leaves the full stage, ordinal records and unrelated storage unchanged.
- A mismatched physical ordinal and a request without retained preimages each refuse before publication. The incoming stage and the existing application data stay intact.
- Application preserves the three identities, rotates their physical ordinals and preserves the schema, table identities and the unrelated control record. The readback matches the staged Enum descriptor byte for byte.
- The manifest and hashed preimage retain all three original typed records and identify the changed Registry and XDTO services. The settled repeat preserves the complete observed state.

| Build | Clean control receipt SHA-256 | Publication receipt SHA-256 |
| --- | --- | --- |
| 8.3.27.2214 | `834f7156ffa0938d50c78e3472c18a12b7484dd98fc44b5ad770e58fcbec5095` | `551aa2ea62c6fa2090dee787ab7dda5edbcf04022e7fc1ede014db4b1bc4a` |
| 8.5.1.1529 | `0f558104d9bc4cc50e7489dca1836c5ece5f86ecd5c428c3412bf0358f828741` | `967a2038a860095b23a1c3ec396a77185a99176209b74bd6e00faa85eb16a92c` |

Each disposable database and its two data files were removed when the case finished. The SQL files occupied 16,777,216 bytes per case. All temporary source, runtime and recovery files were removed and their absence was verified. A post-commit inverse remains a separate measurement.
