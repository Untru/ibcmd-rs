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
