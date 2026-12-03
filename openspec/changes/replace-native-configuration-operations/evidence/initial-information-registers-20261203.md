# Initial InformationRegister publication

Final implementation revision: `a6219826701bace90cacd3841b4d5cd0316d9951`.
Independent review: APPROVE; the reviewer reproduced the replay reports,
checked all 175 aggregate artifact hashes, and verified 36 own File candidate
and backup hashes. Review report SHA-256:
`8CAB8D51048D688C36AB82442CF6B249116A2125A7CE899BE230E55FDAF63FB6`.
The red regression at `b083042533b7a12e2001869aa6ac1532d080354e`
failed for the intended missing InformationRegister-family implementation on
all twelve profile/fixture combinations. The same engine now admits these
first-publication shapes without a platform executable or native table copy.

## Native contract

- Independent registers emit a unique clustered `ByDims`; periodic independent
  registers also emit `ByPeriod`, and virtual slice query names even without
  totals. The physical `InfoRgOpt`, `InfoRgSL`, `InfoRgSF` relations are present
  only when appropriate, with no fabricated application rows.
- Recorder-subordinate registers bind their actual declared document's
  `RegisterRecords`, then emit the measured recorder, line number, active
  fields, unique clustered recorder key, ordinary dimension index and first
  recorder-owner cache section. Three out-of-order recorder registers on
  each profile establish the UUID-ordered first section independently of the
  catalog owner's hash-map ordering.
- Generate metadata registry records, the seven generated types, type set,
  five presentation properties, ordinary write-mode HelpProps property,
  defined-type dependencies and record/set/key XDTO types from the same
  verified metadata. Typed owned command properties follow command groups;
  root register HelpProps join the physical-owner traversal before other
  makers. Native data storage / defined types and Boolean-resource functional
  options are lowered using shared physical and cache contracts.
- Independent controls verify both MainFilter settings and both
  DenyIncompleteValues settings of periodic and recorder-subordinate
  dimensions; these settings do not invent additional physical relations.
  Boolean-resource functional options also work on measured periodic and
  single-recorder subordinate registers, not only nonperiodic independent
  registers. XDTO member, shared and emitted standard property names cannot
  collide within a generated record type.
- Applicable unindexed common attributes are appended to the register fields,
  with their shared existing field numbers, and occur in both record and key
  XDTO types as measured in full combined 27 and 85 native snapshots. A
  shared-attribute planner regression checks this arrangement on both profiles.

## Exact native replay and own File publication

| Fixtures on each platform | Native cases | Typed empty register relations |
| --- | ---: | ---: |
| Plain independent | 2 | 2 |
| Complete existing register family | 2 | 56 |
| Periodic day/second/month/quarter/year and both totals | 2 | 42 |
| Independent and recorder-subordinate | 2 | 10 |
| Resource storage and defined-type fields | 2 | 6 |
| Register-backed Boolean functional option | 2 | 2 |
| Periodic and recorder-subordinate dimension flags | 2 | 12 |
| Periodic Boolean-resource option | 2 | 2 |
| Recorder-subordinate Boolean-resource option | 2 | 2 |
| **Total** | **18** | **134** |

On the two measured release profiles, the replay of all frozen native
`ConfigSave` inputs against the candidate plan matched the complete native
`DBSchema`, `DBNames`, promotion bytes, names-publication contract, all
`288/288` complete SI rows and the exact physical register relation inventory;
each of the `134/134` native register tables had no application rows, matching
the candidate plan. The helper only opened pre-existing independent public
laboratory snapshots; it did not invoke native, mutate a database or replace
an existing configuration.

The actual own File apply executed separately on disposable copies of all
eighteen staged native databases with the platform absent from PATH. Complete
native File descriptor fields (type, length, precision, nullability, case
collation) and index definitions (name, uniqueness, ordered field/prefix
lengths) match all 134/134 register-related relations exactly, including raw
name spelling. The complete newly generated physical inventory has 222/222
matching definitions (normalized case for unrelated relations); all generated
rows, DBNames, DBSchema and 288 SI rows compare exact. The original staged
files remain unmodified, each original backup is byte-identical, the stage is
empty after publication, and repeating the own no-stage apply preserves the
published bytes. This verifies the actual File executor only; PostgreSQL,
MSSQL and source-import/export lifecycle acceptance remain open.

| Immutable native manifest | SHA-256 of manifest | SHA-256 of exact replay report |
| --- | --- | --- |
| 27 all | `E163BBD8E2E4554153E287812DC4BD3245D9A3D7D34C9E1CAAAB854EB4B1E8F1` | `4AE477012DCB7566941C000893478C43B1DAD4ED7485948894998BE6AC43B230` |
| 85 all | `37F004969EE22CA0DCE6A974B213EAAEF5016FB9B42A95FCC208CF12EFBCB532` | `50F279538D83AC21E2C5246F73C5E6BD4A095F99F485E7EC19FEBD81122712F1` |
| 27 options | `EB109A86E95354260856046755615BB48E4A28DA7E50FE284B1B015F25DE23EB` | `737DD6A157BF34B9F4F537B31505A0346603B569540D5A14CF04CBBE99B87D35` |
| 85 options | `B5B80DB4CB0FE434A2FC89989F0B711A0A11E170720C4889FF4868A3586B0EA8` | `FF61EDB60DF650C6F4FAE78913E2B5D9A7F96111538EE8EDA973F33C3CF343AD` |
| 27 periodic | `45CDC3C6F1EC21EA77F1C4EEF1F0A47CF3989CD93FA18B5EFAA9A54422570495` | `9284E09EBF29BFDE3C10A8C60C406F792DA92581098ADF16269EE9B5FF199934` |
| 85 periodic | `FED97F0D9F559ECCE005CFF5037F93C0D62B4D711ED9551F405B6E65755BED1F` | `51506474B8F5F741F250C3DD3D04CE509EF1F81FF0A53A12A776ABF5D33B35D4` |
| 27 plain | `5205BFBEFCABF97F2F6B25A3E5AD2845F23660BC4DC785A39A55F7D0C5C88F10` | `648B182412017A1781FE076BFF42672DE87C9E09032F665CF50D59C073A3BEDB` |
| 85 plain | `D2BE7B5ECEF2C8CF33AA9A9E8649705FDB5121C617BD5265396423E8D97B26E4` | `50EF0EADED7F4B650450AEDCA0BC208BBC0F7005F8893867D1E1C8FD3D7ABC06` |
| 27 recorders | `2F70E72873854DA74FE99F0A482A60B557DABAA0F8FC576CEEAE0249B66EC013` | `7FC6DC23EAAC60BA3A0A6BC516D10E0BE9E5E00BC6A8CF6348EC5A2990754BEC` |
| 85 recorders | `9BF810DBE4AE25DF67F2644CDB34412C7B748B6C6AF2F901FC9F199C84A86237` | `EFEE3A08D8D01A384FD5824B73C1C90F8EE6569473406A8C90F748D6193FF78B` |
| 27 types | `CD65ADA7E4E9F1ECE3B088DD3886D96627BBBA92BDF7ECE131301C09C3AD9BBD` | `BCDEA09EA24F9F7332F32AF7AAC9E226F80918280C2BABD52E47BA43FAF639DB` |
| 85 types | `157FBCADDF23B3B97FEC176D935AF030AA606E6ADE2743DB1B2934EE2F3E0BEB` | `655F2266499C28B25710796543D3E1218D26C57C82C66D1BA6CC6EEBC30F66BB` |

The twelve original reports above are byte-identical in the final replay.
The final aggregate manifest contains all eighteen independent native
manifests, planner and own execution reports, stage/applied snapshots,
candidate backups and outputs, and gate receipts (175 hashed artifacts).

| Final immutable evidence | SHA-256 |
| --- | --- |
| Aggregate final manifest | `02738B5B4DFECE6D86DBD555351ED77BF45D83926A6EE82C3C27F392776F773D` |
| Final independent review (APPROVE) | `8CAB8D51048D688C36AB82442CF6B249116A2125A7CE899BE230E55FDAF63FB6` |
| Final read-only replay executable | `6DA6553BEB73BD2A03143D74BED4616FCDC99E702FE567DF95013C38CDF6DB2F` |
| Final own File apply executable | `526E30B6CE9DCBC02956FE7064B0A0F28A9E13B86BC3CA250E8E8FB875C59779` |

Both executables were linked using exact `cargo build --message-format=json`
rlib mapping of the implementation revision. Public controls, hashes and full
reports are retained outside this repository. No source exports, private
objects, credentials, raw metadata or database files are committed.

The complete bootstrap integration suite passed (`127/127`); unit suites of
ibcmd-restructure (`58/58`), ibcmd-restructure-engine (`186/186`, one existing
ignored) and ibcmd-schema (`137/137`) passed. The focused tests exercise
eighteen positive register variants and twenty negative profile/variant
combinations. Clippy `-D warnings`, formatting, OpenSpec strict validation
and the policy guard passed. The physical adapter guard retains existing allowances and
adds one empty production scope and measured typed XDTO writer occurrences.
There are no new UUID or application name routing literals.

## Remaining acceptance

The complete backend/source and update/dynamic adoption matrix remain
open. Additional indexed or master dimension layouts,
multiple recorders, recorder-periodic layouts, forms, actual data/history
effects and other unmeasured register consequences still need their own
native contract. They are refused before publication; no native fallback
is introduced. The task remains open until the full autonomous lifecycle
and release acceptance pass.
