# Empty separated File registries (#1614)

## Reproduction

Windows x64. The report concerns macOS arm64, ERP and 8.3.27.2490. The independent reproduction uses only synthetic metadata, on native 8.3.27.2342 and 8.5.1.1529. The reported database was unavailable. Other layouts can produce the same diagnostic.

1. Use the empty 8.3.27 XML, its language and the tiny-source CommonModule from tests/fixtures/file-infobase. Match the XML dialect (2.20 or 2.21). Declare a CommonAttribute Area with AutoUse=Use, type Number(7,0) nonnegative, DataSeparation=Separate, SeparatedDataUse=Independently and ConfigurationExtensionsSeparation=Separate. Bind DataSeparationValue and DataSeparationUse to session parameters AreaValue of the same numeric type and AreaUse of type Boolean. The descriptor templates come from CommonAttributes and SessionParameters under 8.3.27.2214/combined/native in 1c-fixtures.
2. With native ibcmd, create a fresh ru_RU File base with --import, apply --force, export, dump a DT and restore to a fresh directory. The restore matters. A direct 8.3 creation used mixed-case table names and hit a different lookup refusal. With ConfigurationExtensionsSeparation=DontUse the release applied successfully on the 8.3 control.
3. Append a comment to CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl. Run the Windows v0.0.15-alpha release (ZIP SHA-256 ea21306073c6009628ec59fb80e1ac957bd660af5beb03675d8040b058a59b12) with --telemetry infobase config import files --db-path=<restored> --base-dir=<edited> CommonModules/ФайловаяБазаПроверка/Ext/Module.bsl. Copy the closed staged base before applying. ConfigSave has the owner, its .0 body, root, version and versions.
4. On separate copies run the release and the patched binary with --telemetry infobase config apply --db-path=<copy> --platform=8.3.27 (8.5.1 for the other profile), and native ibcmd infobase config apply --db-path=<reference> --force. Export both successful results using the same native ibcmd for each pair.

## Observations

Both releases of the platform produced uppercase restored registry names. The four empty tables have a _DATASEPARATIONUSE53 Boolean and nullable _FLD54 numeric(7,0) suffix. The two Info tables have unique _S_HPK@ (separator, ID) and _S_PK (ID) indexes. The two Restruct tables have nonunique _1 (separator, data ID) and _2 (data ID, type) indexes. The test varies the system table allocation numbers independently of those names.

On both profiles the released converter refused with "first File publication has an unsupported _EXTENSIONSINFO registry layout". The patched debug executable at 844e0c72b (SHA-256 9f6dd301a9c25691228fce5ddd6cf97e9ae9b5b5edb391e022e9790068b7c191) and native apply succeeded on the same staged input. All eight native export files matched byte for byte for each pair, including ConfigDumpInfo.xml. Compared with the initial export only the module and ConfigDumpInfo.xml changed. DBSCHEMA bytes, registry columns and indexes were preserved, ConfigSave emptied and repeat apply did not change the .1CD hash.

| Platform | Exported module SHA-256 |
| --- | --- |
| 8.3.27.2342 | ae9d8c7fa8f014a91453ca56fad54ea8c79c9c61a39577f19e047a2bc8336333 |
| 8.5.1.1529 | 0f46628740adc89b8042d5a16273e1524f38435182c4906e2697bc1cd665a8ea |

The file_snapshot tests filtered by separated_registries reproduce the original refusal and check the successful module bytes, empty registries, unchanged schema, and unchanged database and previous backup on schema, width, index, pending CAS and descriptor refusals.
