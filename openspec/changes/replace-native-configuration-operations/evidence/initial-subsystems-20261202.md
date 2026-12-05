# Initial subsystem graph and service publication

The first admission probe on the complete public Coverage stage failed on a
nested subsystem without a name in the closed descriptor context. The permanent
test `nested_subsystems_publish_the_complete_descriptor_tree` failed for this
same reason on the prior planner, red log
`711325F0D045860811F054277ECE2E06AF667705645BB7D7405DE9C22F441402`.
The corrected planner binds the complete tree through the typed collection,
validates one owner per descriptor and reconstructs each descriptor in its
actual scoped source path. The registry uses preorder and both native flags;
the properties traversal visits subsystems after common forms. Content groups
use the native hash iteration order; each group's member list is reversed from
descriptor order; the single-command section is an independently sorted UUID
set. A command-interface asset has complete typed admission and is preserved.

All native reference cases independently created, imported and applied their
public synthetic source. The candidate receives the immutable pre-apply stage
and compares schema, DBNames, publication, promotion, generated data and all
sixteen inflated SI rows.

| Native reference | Successful exact cases | Manifest SHA-256 | Replay SHA-256 |
|---|---:|---|---|
| Tree, interface (both profiles) | 4 | `36F801C49CE12DF43489C1C3C812F2FFB9299B433DCE42EC0B86EE89A138787D` | `1568F04D10D898DD8DDC97E5FB3C07C0BC21FC07600B190486080EC095859D3C` |
| Composed memberships and explanations (both) | 2 | `5759562E4EFA67E797E649795A2D854A804BE5B77416564F1C17A14BE803A1B1` | `CC820EA16951E414C358FE6B141BE0FE1D44E819965BB19A69DA20F05818AE40` |
| Empty and mixed single-command flags | 3 | `4D2911927100FE34B244609320711EB896F4B8D78EC46B3337D0F73E4C7EAF44` | `9C740874DB5D8DE04EBB5E58A96055586F1E0D41E4A80ED31C6689CE71D15CB1` |
| Fresh identical-source 85 empty-flags | 1 | `88E3BC32A7157E0E0FD5DF169DF42C4C0ADC66C657717DF110340922047A4940` | `59BCFD0424FD504453E2C7C1311A6E41BD85CFC8D729BCE6875D64A45FDA4097` |

The original 85 empty-flags native staging row has a declared count of 45 and
46 serialized versions pairs (raw SHA-256
`025322F8EF795EDC509365236E6E3950F43C1AF55F55014A44ACC70125E120AD`). The
existing strict admission correctly refuses that snapshot before publication;
the fresh independent native execution with identical source hashes has a
consistent inventory and byte-exact result. The original evidence is retained.

10/10 valid new controls: all 160 SI rows exact. All 38 previous comparison
reports remain byte-identical, with 60 valid cases and 960 SI rows, including
the additional-order controls. Overall 70 valid controls / 1120 exact SI rows.

- General helper `78E3A2E6FC3E50552096C0F1D7ECBFD7EFA39B779118D0AD115AE4941E46317B`.
- Composed helper `39609C7EAAD4B5D22E15B82CB71EEAD66C4B5A59E4536D24B99F86422D6C1F97`.
- Historical replay log `F6CCEE3EDA06AB473FE622317F1158F74FF4360D220135937E7E657CE5F603CE`.
- 181 engine unit and 81 bootstrap tests pass, one existing ignored:
  `0200A5D223DBBA25DDDE38FB66303A319AA5540211EA5B336E5A615234ACA9A7`.
- 91 metadata-model unit tests pass:
  `688DA088E9A6F5F0148511820B67F7C9220EC8F051C48B40774642F625AA3FAD`.
- Clippy (engine, metadata model, restructure and schema, all targets) passes:
  `5B964835E9553AD12B9015F39EFEC05F28196EF0DB7E1F10488FCDB75A749435`.
- Policy guard: the only baseline delta is the new scoped source file with an
  empty occurrence array; all prior baseline bytes are retained.

The full public Coverage staged images on both profiles now advance beyond
the original nested-name refusal. The next refusal is the stored CommonForm
name containing `#`; it is a separate registry identity issue. This does not
claim full Coverage or a full native-free executor lifecycle.

## Independent review follow-up

The initial review (SHA-256 `7A6AE3B52F260692784EB809679AAB70510100665AC560652A66533632CA1FFD`)
identified three concrete gaps. The corrected planner binds the content IDs to
the actual registry (including inline metadata members), and restores native
localized line breaks in both synopsis and explanation. A permanent regression
asserts the complete subsystem registry records in preorder, exact flags,
complete picture values/order, explanation values, membership/command rows,
and accepted, malformed and unrelated interface assets.

| Additional independent native controls | Valid exact cases | Manifest SHA-256 | Replay SHA-256 |
|---|---:|---|---|
| XML with physical CRLF | 2 | `1352BCB0604FE3EAA14299934D890E49C0A889755EF78DD64CD5BB2B227A8FD9` | `DD0770F119AE054BFD04578F886D5C19B2AFC1928094E2FB0CC83AD8B6C5F5B6` |
| XML with physical LF and explicit CR | 2 | `5575E3B1D83165F96A0EE8456C2F6882F8185B58D88402F0B2F96DFC0BE9C9B0` | `8405622E5BBA3221DA86BAA6567D59B8DBB5E560356692BDDB85FCC4FE77BCE0` |
| Colliding Subsystem/Filter/Catalog/Document/Enum explanations | 2 | `1AB3045619B52844F31EE35FFCC89680B6A84221CFE632D495EA2FFE814C8EC3` | `D586DD99BEDAFE4C02BC3BDEB0EA26EF67C177CA9365668AF41577F283DF4B3C` |
| Inline catalog member, 27 | 1 | `5C69475FCF7D21313C9916AFCAA96C7B99110248415D009182B8E03942A2E610` | `33C859DB07C8EC5FF9F8D49E501F62ED7F9DC29EA6796A67BA66B873F0CA3392` |
| Inline catalog member, 85 | 1 | `C6767C608DB172C91DD76960F52E9AF150D7C02E57654B46CF1F2E60108FB365` | `46C6669973C58C5163D938D48BC8DB0BFBE2FA15736EE92FBE329412C3099A57` |
| CommonModule member, 27 | 1 | `ED72642B426D9B63259AF6AC87F0D6C710F486056F1A801546BD3684B7352831` | `563DA86C4F36C237BD3BC8072AD9AFEC3ECC76C9F614E19DA3896C8AEA1762A2` |
| CommonModule member, 85 | 1 | `ADC354880CA286844511830737AEC353F11F370B206CFDF405A6DB7E9C2FDCC7` | `059338813A9D8F05020F12E4C968888C3F6647494F2B250112DF1D064EB9CB08` |

Bare-LF controls on the original commit demonstrably lost a CR in the registry
and explanation; the corrected projection matches both native XML newline
styles, preserving explicit CR and quoted text. Native refuses both opaque and
nil content UUIDs during import on both platforms (unknown metadata object):

- 27 opaque `104BD88C02E7660C7656E91B7F1B31399FE0DB9772C5941AEE5FCC533E55E3A7`.
- 27 nil `1ED63B840929C2F9A05642FDDA7BFA5B8221702E35993A4E9D6E7DCA6B4909EF`.
- 85 opaque `386B2D68E851BBAEBAD75576A85CE1E644EE530E1A94A3527D1AE588A9011D5C`.
- 85 nil `B5B535CBD9BA88524BBABD7BA5AA11E16192669BD6A7AE57B0360A9FC7D43BDD`.

All 42 preceding report sets are byte-identical, including the three malformed
native inventory refusals. Overall 80 exact valid controls / 1280 SI rows,
including typed relations and initialized rows in the composed controls.

- General helper `A5D97E2F677CEE50292D47B2A378A767126354A7B6D637CCCCEF0C3ECAA62632`.
- Composed helper `0B1857BFEDCC071F458BCEF1578F299D4E57331F591712B0D13B887EE16BFB62`.
- Historical replay log `DC4767493842D1D73961F9F5D294A5B3ED6DBB121814B142F80DEC24412FFDF2`.
- Tests: 181 library + 83 bootstrap pass, one existing ignored
  `AC472D88789236919733B0B958C02CF0C85006EED28118B8A0AED0C41B112FA1`.
- Clippy `C7DA2DDB3315E8B648FC8A941F79768DE0C6122D6F2B80EB53F56F41A68B0C80`,
  policy guard and format check pass; no further baseline changes.
