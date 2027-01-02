# File import of retained Catalog attributes (#1616)

## Inputs

Windows x64, native 8.3.27.2342 and 8.5.1.1529. The original macOS arm64 environment and 8.3.27.2490 were unavailable. Use isolated synthetic File bases and separate server data directories.

Start with tests/fixtures/file-infobase/empty-xml-8.3.27 and its language. Add Catalog CovTemplate from the 8.3.27.2342 catalogs set in 1c-fixtures. Use tests/common/owner_members.rs attribute_xml for a direct Catalog attribute DemoField (540a9308-dae9-4add-9613-ec5c46241350), changing string length 12 to 20. Use XML 2.20 or 2.21 for the corresponding profile. Create a fresh native base with --locale=ru_RU --import, apply --force and export the canonical XML.

## Reproduction and controls

For each edit use a copy of the closed database and its canonical XML. Keep all identifiers. Compare independent native import → apply → export and save against the edited tree imported by ibcmd-rs with --telemetry infobase config import --db-path=<copy> <tree>. Save the staged configuration as CF and extract the Catalog entry e2febc47-2d9f-5ec9-b443-4206d78615a7 from both archives. Separately run native apply and export on a copy of the Rust stage.

The Windows v0.0.15-alpha release (ZIP SHA-256 ea21306073c6009628ec59fb80e1ac957bd660af5beb03675d8040b058a59b12) accepted an unchanged tree on 8.3.27.2342. Length 50 and Boolean each failed the export-back check at Catalogs/CovTemplate.xml with identical pre/post database SHA-256 8bc62a05e68626487f8852476abb6e6ad2e214ed27d1a0de0c718b5223ca9a20.

## Results

The patched debug executable (SHA-256 58af9cd554851a4b58be433957f6f2c5fbb0098991c62b29ff038ed88f050a63) accepted each edit on both platforms. All six staged Catalog entries matched native packed and unpacked bytes. The unpacked SHA-256 for each edit was the same on both builds.

| New type | FillValue | Unpacked SHA-256 |
| --- | --- | --- |
| String, variable length 50 | empty string | 745a653d52aec90e2207cddf02694c982cf4a3809cd598ed9869c3ae4358cb9f |
| Boolean | false | 2a35488b3ddd89c0f853f56e37b7f4d4258c34490400ea46ac159c9311ff0069 |
| Number, 10 digits, scale 2, any sign | 0 | b9c46fecfeb89311a5e009c816b067cd63078e466bcd1eea9c5bd6fbef298c9d |

In each case native apply accepted the Rust stage. Both the staged export and native re-export matched the independent native tree in all three content files. ConfigDumpInfo.xml differed between independent generations.

This covers import. Own structural apply refused without changing the staged database bytes on both profiles. 8.3.27.2342 is outside the explicit structural builds. On 8.5.1.1529 the existing S1 admission rules rejected the changes.

The integration regression file_infobase::existing_catalog_attribute_edits_stage_only_the_selected_type adds a sibling of the same original type. It compares all content files and active CONFIG rows after success, and the database and previous backup after an unsupported edit.
