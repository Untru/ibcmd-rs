# Saved sample evidence for #1650

These are read-only Python checks of saved archives, native trees and prior
exports. They do not establish the output of a rebuilt binary.

| Platform | Stored rows | Rows with source paths | Service rows | Refused forms | Unexplained rows |
| --- | ---: | ---: | ---: | ---: | ---: |
| 8.3.27 | 30,004 | 30,000 | 4 | — | 0 |
| 8.5.1 | 31,645 | 31,450 | 4 | 191 | 0 |
| 8.5.4 | 31,671 | 31,136 | 3 | 464 | 68 |

For 8.5, the archive keys match the export log keys exactly. Each reported
output exists in both trees. The service rows are root, version, versions
and, on 8.5.1 and 8.3.27 only, a deleted list containing zero entries.
For 8.3.27 only the native baseline was available. Of the object rows,
29,932 match the paths of the same IDs in the 8.5.1 report. The remaining
68 map to native catalog and form files through ConfigDumpInfo.xml.

All three archives have 33 owned template descriptors across 20 owner kinds
and all ten template types. Each owner contains the template UUID. The two
earlier samples use revision 2 and header 3. All 33 on 8.5.4 use revision 3,
header 4 and trailing action 1. Types 2 and 9 have no stored body here.
The 31 bodies yield 32 files because HTML has a separate language page.

The four remaining unexplained rows are Queue .1 containers. Their text
members match the native manager modules byte for byte (3, 41, 64 and 82
bytes). The 68 rows therefore account for 69 files. The missing derived
ConfigDumpInfo.xml is the seventieth file.

For all 16 differing report forms, replacing `cfg:ReportObject.` in the
native bytes with `cfg:CalculationRegisterObject.` reproduces the entire
prior export. The report descriptor tag moved from 20 to 21. The root
corrects the descriptor family, but `parse_indexed_generated_types_from_text`
treats every tag 21 outside AccountingRegister as CalculationRegister.
