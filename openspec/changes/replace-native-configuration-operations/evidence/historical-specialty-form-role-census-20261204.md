# Historical specialty Form role census (#817), 2026-12-04

Read-only joins of frozen native File infobases and their matching exported
source trees. Only declared Form UUID membership and the HelpProps property
shape/codes were inspected with the project FileDb reader. No platform
source command, application database write, large-file copy or private
application XML/identifier appears in this record.

| Historical reference | Exact platform | Successful native receipt SHA256 | Assigned Forms | Foreign refs |
| --- | --- | --- | ---: | ---: |
| BSP | 8.3.27.2214 | `47731ff37b5d8e47a001e1b34bbdcbc3c7ad8737f4a089ecb6312f1ed961a960` | 133 | 0 |
| BSP | 8.5.1.1529 | `c34450191e1ccda19c06c31d41bc3e1dc4d743cf4d1262a891fd26e6808e3288` | 138 | 0 |
| ERP | 8.3.27.2214 | `e152d559b0270db89bceb652331e4b45031a9913bbb6b6ec96e1a12832d28469` | 1213 | 0 |
| ERP | 8.5.1.1529 | `70a8c61ba5128f1284517394b969662bb6822daecdce10b6838937e2641071c7` | 1213 | 0 |

The two ERP aggregate distributions are identical. The historical BSP
postimage SHA256 is `87689e692f9a5c1536888592d982c3376733e52266455dfafa8eb42306af19cc`
for 27, and `7feb0272f7499f51b7f21670575ef7022ad036509e5a793fd570287588b071e5`
for 85 (the latter checked unchanged before/after the repeated reader).
The exact read-only scratch census binary SHA256 was
`17ba43d96ae5180ae03cb229a3333a7eb3de477ffa2dfa9d34dc5cd99d6fa8eb`.

Every assigned Form had HelpProps property 1 `{"B",1}` and property 16
`{"N",code}`; Forms with a separately stored help page may additionally
contain property 0. The scope below does not assert support for changing
those help assets or unmeasured opaque Form companions.

| Declaring family | Source assignment | Role code | BSP 27 | BSP 85 | ERP 27 | ERP 85 |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| BusinessProcess | DefaultObjectForm | 0 | 1 | 1 | 20 | 20 |
| BusinessProcess | DefaultListForm | 4 | 1 | 1 | 20 | 20 |
| Task | DefaultObjectForm | 0 | 1 | 1 | 2 | 2 |
| Task | DefaultListForm | 4 | 1 | 1 | 2 | 2 |
| Task | DefaultChoiceForm | 5 | 0 | 0 | 1 | 1 |
| DocumentJournal | DefaultForm | 4 | 2 | 2 | 57 | 57 |
| FilterCriterion | DefaultForm | 4 | 0 | 0 | 3 | 3 |
| InformationRegister | DefaultRecordForm only | 3 | 57 | 58 | 489 | 489 |
| InformationRegister | DefaultListForm only | 4 | 68 | 72 | 559 | 559 |
| InformationRegister | DefaultRecordForm + AuxiliaryRecordForm, same Form | 3 | 0 | 0 | 1 | 1 |
| InformationRegister | DefaultListForm + AuxiliaryListForm, same Form | 4 | 0 | 0 | 2 | 2 |
| AccumulationRegister | DefaultListForm | 4 | 0 | 0 | 49 | 49 |
| AccountingRegister | DefaultListForm | 4 | 0 | 0 | 4 | 4 |
| SettingsStorage | DefaultLoadForm | 10 | 1 | 1 | 2 | 2 |
| SettingsStorage | DefaultSaveForm | 11 | 1 | 1 | 2 | 2 |
| **Total** | | | **133** | **138** | **1213** | **1213** |

An isolated InformationRegister auxiliary assignment was not found; the
paired alias evidence establishes only the exact matching default and
auxiliary Form identity, not a different or independent auxiliary Form.
No CalculationRegister assigned List Form was present in these historical
postimages. Its typed register descriptor layout has the same declared
list Form role and uses the already measured shared List code; dual-profile
generated planner/public File tests establish the own projection, without
claiming an independent native CalculationRegister role measurement.

Other unmeasured auxiliary-role assignments and collisions between distinct
specialty roles on one Form remain fail-closed.

The sanitized repeatable reader is `examples/owned_form_role_census.rs`:
`cargo run --example owned_form_role_census -- <frozen-db> <frozen-export>`.
Use the same frozen native postimage and its corresponding historical export;
the reader does not generate source or modify either input. The tracked
reader was independently compiled and repeated on BSP 27: all 133
assignments and groups were identical, and the postimage hash stayed exact.
