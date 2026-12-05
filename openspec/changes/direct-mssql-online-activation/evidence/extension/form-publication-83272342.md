# Native extension-form publication on 8.3.27.2342

Measured on 2026-12-03 with native Windows `ibcmd` 8.3.27.2342 and SQL Server
2022 16.0.1220.3. The starting point was a disposable database initialized
with the synthetic Coverage base and `CovCombined.cfe` from the pinned
`1c-fixtures` commit `5c77f42be7cf67ea5dace3d57ed7fff27e42cf00`, under
`coverage/8.3.27.2214/extensions/combined`. The decoded CFE SHA-256 was
`fc699e037800a3b90a6342bb9066383cc2581cb5dceb6f1338cd1c2b51aa7049`.

1. Import and apply `input/base`, load the decoded CFE and apply it as
   `CovCombined`, then export the active extension to XML.
2. Copy the export and change `web:Tomato` to `web:Linen` in the `BackColor`
   element of `CommonForms/Cov_ActivationForm/Ext/Form.xml`. Import the copy
   with `infobase config import --extension=CovCombined`.
3. Use `scripts/apply-trace/capture.ps1` with `-StrictPhysical`,
   `-IncludeStatements`, `-KeepRaw` and `-KeepXel` around the native command
   `infobase config apply --extension=CovCombined --force --dynamic=force --session-terminate=disable`.
   Run `check_capture.py <capture> --require-physical` and export the active
   extension to a fresh directory.

The apply returned 0 in 6.1 s and reported generation
`8e46b46385bab34d309494f0a3d94a67877dbeb3`. The strict artifact gate passed.
The trace contained 745 events with zero dropped events or buffers. The raw
`events.xml.gz` SHA-256 was
`aa56a0a34f43959f0e58711fa3c694ba909d8252114584be91378d22d1cc19d9`.

The staged 811-byte part for `347352c0-e0a5-59f6-8bcd-f46468ed39b0.0` and
the new CAS row `1ca7ae3508cb8897400baa109a8191a77d92200d` had the same
SHA-256 `807aca93a6f751d26f434d775a044c8fea78e6e4f68a60cc129ec24a219f1245`.
`ConfigCASSave` went from 44 rows to 0. `ConfigCAS` kept all 42 existing
physical parts and gained 15. The extension registry row changed, the six
main `Config` parts were unchanged, and the schema remained at 89 tables.
The snapshots also recorded writes to `Files`, `Params`, `_DbCopiesInfoBaseUse`,
`_ExtensionsRestruct` and `_ExtensionsRestructNGS`.

The proposed and published trees contained the same 46 paths. All 45 source
files matched byte for byte, and only `ConfigDumpInfo.xml` differed. Compared
with the original active export, the only changed source file was the form.
This verifies native SQL publication and re-export without an attached
client. Session visibility and workload behavior require their own runs.
