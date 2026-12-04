# MSSQL 8.3.27.2214 preflight

## Extension root

The Windows release of ibcmd-rs 0.9.0 refused a small extension with the generic Configuration identity, envelope or ChildObjects diagnostic. A comparison of its active XML and EDT XML isolated one layout difference. The same scalar ObjectBelonging was placed first by the native export and immediately after ConfigurationExtensionPurpose by EDT. The two roots had the same identity and purpose. The upgrade changed the version and added 11 common modules.

A clean-room XML unit test reproduced the refusal before the fix. With the fix, the same test admits the two layouts and rejects a changed owner, purpose or UUID. A separate read-only invocation of the revised comparator on the control pair recognized exactly the version change and the 11 common-module additions. No deployment result follows from this comparison.

The next dry run on a restored SQL Server copy progressed through compilation and identified two descriptor differences. The common module and the borrowed language put ownership after the comment in the EDT tree. The EDT language also writes an empty `InternalInfo` on multiple lines. The normalized comparison retains the ownership value and all nonempty internal information. A repeat dry run compiled the proposed extension and exported it back to the expected tree. The report marked `executed: false` and showed that activation would still be required. Both staging tables were empty.

## Adopted metadata and forms

The active image of the larger extension was exported on the same copy. The property projection fixes brought the count from 144 failed rows to 39, with five opaque rows in both runs. Of the remaining failures in that run, 32 base forms rejected a `ChoiceParameterLinks` collection at slots 26 and 64. The affected native rows include matching `5006` and `5007` entries with path `1,{0}`. The corresponding source represents this path as `<DataPath>0</DataPath>`. The regression keeps this value and continues to reject mismatched mirrors and zero used as the owner of a two-segment path. The next export had seven failed rows and five opaque rows, with no remaining form failures.

The four empty subsystem command interfaces are valid stored rows that produce no XML file. The event subscription's `Notify` state keeps its property state without emitting a `<Source>` value. Reading this subscription also restored the child lookup for `Configuration.xml`. The adopted register dimension keeps `<Type/>` after its stored empty type pattern has been decoded. The resulting export accounted for all 1,872 storage rows, with zero failed and zero opaque. This confirms active-source export on the copy and grants no permission to write.

The full localization load on the copy passed active export and reached root comparison. The English text of `DetailedInformation` changes, while the Romanian and Russian values are equal. A clean-room test now admits this text edit and a second test checks that the stored edit preserves the other languages and rejects a different original value. The whole-tree dry run got past the description refusal. The remaining root mismatch includes an incoming `xr:PropertyState` for `DefaultRoles` with state `Extended`; the active export has the same role list and no such state. The incoming configuration also adds two adopted register descriptors and removes one with a different identity. The controls and adopted schema effects still need a storage proof. No rows were staged.

## Main configuration and localization

A read-only main-config comparison on the copy admitted localized labels and attribute formats as presentation changes. The structural refusal still includes two independent register additions, four resources added to an existing register, a new constant and added enum values. The source conversion preflight also identified an unsupported EDT project control file in both the main configuration and the larger extension. A translation dry run reached the default file budget when reading the main project as the extension's base. With the source converter's file ceiling, the same input reached the project-intent check and reported an unsupported configuration extension flag. The focused regression verifies the observed `Extended` flags with the existing namespace and duplicate checks.

Read-only inspection of `DBSchema` and `Params.DBNames` separated the register shapes. One new register needs a typed-reference dimension and a value-storage resource. The other needs a typed-reference resource index. The existing register stores its dimensions first, its resources next and its independent separator last, with that separator referenced in both table separator lists. The observed `ByDims` is clustered and unique. Each of the 72 inspected resource indexes starts with its resource followed by the dimensions, is nonclustered and unique, and has its own `ByResource` number tied to the same member identity as its `Fld` number.

The shared independent-register entry builder now reproduces the main table layout, including the independently numbered typed resource index and both separator lists. The existing extension path uses the same builder under its existing restrictions. A synthetic test checks the native index declaration and the order of its generated SQL columns. This change does not enable new main-configuration operations in S1.

Both new registers belong to an exchange plan with automatic registration denied. All 371 existing nonperiodical independent members with the same policy still have their own `InfoRgChngR` number. The main-configuration plan must account for the corresponding change-registration tables even with automatic registration disabled.

## Remaining gaps

- The observed additions to the main configuration still require storage layout, data and cache proofs. Do not activate a staged image on the strength of a presentation-only comparison.
- A full upgrade still needs to compile the replacement trees and verify their round trip. Keep rejecting a complete load when any record or source change is unresolved.
- The localized source must still be generated and compared in full. Matching the dictionary inputs is only one prerequisite.
