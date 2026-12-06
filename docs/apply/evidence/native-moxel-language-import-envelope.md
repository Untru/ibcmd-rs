# Fresh native XML import: MOXCEL language envelope (#817)

Measurement date: 2026-12-03. The measured difference is confined to
the unpublished MOXCEL language-record flags, not the public language
names/settings or spreadsheet cell/formula content.

## Same-input native compact controls

The actual current Coverage PostgreSQL 8.3.27.2214 native XML-import
reference has 109 spreadsheet template bodies with a single Russian
language descriptor. The previous candidate writes a leading `1`
instead of the native `0`; the rest of the decoded body matches.
The frozen 8.5.1.1529 native CF reference has 118 such records, but
that CF route is not used as proof of native XML import. The recorded
route-specific language census SHA-256 is
`a780983ee389ff2c9f9da8c02a67b920035f3be4290b15efb39eddddece88b13`.

To isolate the actual XML-import behavior, take the pinned clean-room
Coverage donor (one empty row, two columns, no drawing) at fixture
commit `5c77f42be7cf67ea5dace3d57ed7fff27e42cf00` and generate ten
language settings variants:

- named single Russian and English;
- two named languages with each current/default combination;
- entirely absent settings, explicitly empty settings, empty current
  with named default, and named current with empty default.

Run genuine native create/import/apply/export on both exact builds,
with configuration default language Russian or English and with
English/Russian process locale controls. All six compact infobases
complete. All 60 staged and all 60 applied native language records
have **both unpublished flags zero**, regardless of descriptor count,
current/default language or process locale. The public settings in
the source and native export remain semantically equal. Native oracle
index SHA-256
`0e8b8c53664382a31e45314e6bbdf08e30284b0e2e69ce3aba68b0c6551f84ea`.

With the previous sealed candidate `5e13d78af3af6dcf55eebea252c07ce0ed0af0a7`,
all six same-input native-free CLI lifecycles succeed with verification
enabled. Across both boundaries they record 0/120 equal complete language records,
but 120/120 equal other decoded fields. Baseline candidate index
SHA-256 `9407d807d1fa6232ef919a2d7a67843d5452ae9a95fcc5954b2c79406189c4b6`.

These flags are intentionally opaque: the XML does not publish them,
and the measured native fresh-import rule is not a general claim
about all historical stored spreadsheets. In particular the existing
historical complete raw writer witness with leading `1` remains valid.

## Implementation and regression

The schema owns separate explicit language-envelope profiles. All
XML-to-blob compiler and source-audit entry points use the measured
configuration XML-import profile (zero flags). The lower-level
historical stored-body writer retains its previously evidenced
nonzero profile. There is no host-locale or object-name guess.
Existing target-aware partial import still retains the exact original
language record when its public settings are unchanged. An edited
public language tuple keeps its new record. The genuine prior
partial-update fixtures remain unchanged; their original former
candidate bytes are still replayed through the preservation function.

The permanent generated regression at
`685f23c3386837aa829a661e7194b1f5eb00401d` fails on the old leading
`1`, expected `0`, before the change. Red log SHA-256
`3c1b79cf4978b576f4646c840cd4b80734cae381d711c13f22c7d1122b1f547d`.
Fixed implementation `058beb7715d6fca18a9bf0551fca69e01e31eefb`.
The new regression checks absent, empty, single and multi-language
variants, and independently keeps the historical low-level profile
and public XML-to-blob aliases distinct. Physical adapter policy and
self-tests pass without baseline changes.

The exact sealed iter candidate has embedded clean commit identity and
executable SHA-256
`0164b73483c6fb58a8e2e43c578de3958ee96dded5a60f3a0179bf766d5197fb`.
Local gates:

- `cargo test --locked -p ibcmd-compiler --lib`: 169/169 passed,
  including the long in-memory resource policy regressions; log
  `9b59c56045d879f044094cb0f5915dfa962f987b79804d6b1db42131fbaf3c2c`.
- `cargo test --locked -p ibcmd-schema --lib`: 138/138; log
  `1d8ed287817b2baef4e5425d6557eb4fa3576a50d3f1646739faf5acd532788e`.
- `cargo test --locked -p ibcmd-compiler --lib compiler::bodies::mxl`:
  19/19 after the supplemental historical route assertion (prepend the
  required BOM to raw body text before parsing it; test-only change);
  log `442871912b0094a1060c02def33a355f7406ff883dc4be5e9922e99d818bfc68`.
- Affected two-crate all-target Clippy with `-D warnings` passed; log
  `e6161712a245c528c106d48abfe57b3c3e045ff0c1bd6c93da873ded48964a32`.

## Exact compact and full same-source candidate results

All six compact native-free File CLI lifecycles complete with verification
enabled. At staged and applied boundaries, the fixed candidate matches
all **120/120 complete decompressed MOXCEL plaintext bodies** byte for
byte, including the previously different flags and all other fields.
All spreadsheet XML exports match the direct native export; the only
unrelated file difference in each compact export is ConfigDumpInfo.
Candidate compact index SHA-256
`bd38aab10539be4c0d7b9131d3b08d5543b451145f6dad6c481febd301b17095`.

The exact fixed CLI also imports the full pinned Coverage source into a
fresh disposable PostgreSQL 8.3.27.2214 database, applies, exports,
repeats and drops the owned target. At **both** staged and applied
boundaries, the independent actual native XML-import SQL comparison is:

| Coverage MXL measurement | Former candidate | Fixed candidate |
|---|---:|---:|
| Complete language envelope | 0/109 | 109/109 |
| Complete decompressed plaintext bytes | 0/109 | 109/109 |
| Non-language fields unchanged by fix | — | 109/109 |
| Exact spreadsheet Template.xml exports | 109/109 | 109/109 |

The whole source export remains 2626/2627 exact files (the already
identified independent ConfigDumpInfo difference), and repeat state
is exact. Full candidate run-index SHA-256
`ae6c4803eb4b0e3ea630713cf2168b3b985be1a4706d43232288df35258b0a58`,
full comparison aggregate SHA-256
`0dc4bb20447845ffb49fcc670ae3d0c04bafe288c8e8b303e0ce0c953abcd3d7`.

No full native typical-configuration rerun is required for this class.
The sealed candidate separately repeats the combined public fixture
gate on both exact builds: native CF export and independently compiled
XML-to-CF readback each export 109/109 and 118/118 spreadsheet XML
files byte-exact with the respective public sources. This is an
export regression gate, not a claim about 8.5.1 full native SQL XML
raw import. Gate receipt SHA-256
`f1168af91aefeb73f583bc3f00a3047586e4ed69749bc2ea990f4736dee26e46`.
