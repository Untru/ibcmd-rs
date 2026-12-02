# Native stored metadata name domain

The complete public Coverage stage advanced beyond nested subsystem binding
on both 8.3.27.2214 and 8.5.1.1529, but refused a CommonForm name containing
`#`. The previous initial registry validator incorrectly reused the BSL
identifier grammar. The permanent regression was red on the previous code
(log `D23018B70BC4541CC7B4EC10E2E8CED4A7DBE0CFB4437D761BB5356482A57FCB`).

Independent native create/import/apply measurements establish that stored
CommonForm, CommonPicture, CommonTemplate, CommonModule and EnumValue names
may contain literal hashes, interior spaces, dots and dashes or begin with
a digit. The nested subsystem control further establishes that `.` (including
the literal logical owner separator) belongs to the declared short name, not
necessarily to an ownership link. The corrected planner and source decoder
preserve these names verbatim; ownership comes from the stored collections
and exact owner prefix. The external-code identifier predicate is unchanged.
The shared source-path substitution policy still rejects nonrepresentable
segments and navigation components. Existing invalid-name tests now exercise
actual unsafe path components instead of native-admitted names.

## Independent native reference results

Each valid comparison includes schema, DBNames and its publication, promotion
and all 16 inflated SI rows. Enum controls also compare the actual generated
record tables and row values.

| Native control | Exact valid cases | Manifest SHA-256 | Replay SHA-256 |
|---|---:|---|---|
| Hash within name (four families) | 2 | `702ADE2061811B88375FB25F34B8E3AF869914E7BA5654F6E671637BA238EDEF` | `0AE5B1D773775EB9A86C98F09EF7874303FD5702F392F5E08560D9FA926F0C62` |
| Interior space | 2 | `C27AF1614DF6232F53C0F2466D8FE672C65B8B90303AEF0818BC7BC1452289C3` | `FE6F3AF108605C173DECD333ED7E9C50FF99CEEA97C7F6EC0B6A7F107C07B9F3` |
| Interior dot | 2 | `E0B59A6AF6F2365D65A85BC85FC645E7DF5F19E14829324F7F65B0A0E7F6CAF9` | `8F99F8ABA269C489A9D03F4A045EC3F1243C308052BBEAD8D2B7FA2D9F70D423` |
| Leading digit | 2 | `97E1E1184A2BCDFE35F8CA326B6C3E8496E0C440508A83AF39B224D707BFA916` | `56D52F66C8A074775D21D905D7C13568E7B737C08EE6E4C1933399FAE07FC22D` |
| Dash | 2 | `1D8D93FA82210C9CF9A27064623E893C0525A8BD22D5A0FC1E00AC100BD7B172` | `B773CA5CA296AF9383E6F31AFADF681B05FE38B69E1C3838DEF151E6693EA0CF` |
| Leading hash | 2 | `A5B9B1E4939C405EB15A557FD1C944A7DC874A1657D3F18DB6BF3C9D357B1CF5` | `36F68DD809DB9DB88DC2C90501F5D8A8083C7B2E4FE054ED0B5D3688751C7578` |
| Dotted nested subsystem names | 2 | `5C552CC6DC4AD13B93D98FBA39EE8EF2A9AC63A1226C2BFFFCF8B7AC6CB7A56C` | `04EE089BEF5FA7C60C398B51636F19BF26D7239EA9A6D80CA9B4E20E053AF1B6` |
| Dotted EnumValue | 2 | `30130AECBB20A2585BB0B73A6807B175435E1DE680CAE9BCF925039F1925711B` | `48924D0320FEAFACE889ADC20EAC39E81678A1F13733C1FFD38E5DAD2D9CFF26` |
| Mixed EnumValue punctuation | 1 | `29F63B16CA4FFC6AF6136944FCE8EFDD458DAC15A5A1271C2E036ED8DFE3453B` | `86C048B57AC80BE719760292389E8F628FC0C8F7EBD291F351543FD13DF0A2A9` |
| Fresh identical-source 85 enum punctuation | 1 | `90F6BBED9724E0D1C064F7A99783F934AC655E1BFF7C80C78545291DEF9F6E04` | `298549E865A423525D379CF6D2FCADA7CA9755D3A9D45DDC8522EB1C9DA8C403` |

Original 85 mixed enum punctuation had a native staged versions count of 40
with 41 serialized pairs (raw SHA256
`F27CD96891F5A984244584D98F002B870C03976477F0C208B1C035D574BCA7FF`). The
existing strict count guard rejected that inconsistent snapshot; the fresh
same-source recheck succeeds exactly. No malformed snapshot was repaired or
replaced in evidence.

18 valid new cases / 288 SI rows. All 49 preceding native comparison reports
are byte-identical including three previous malformed inventory refusals.
Overall 98 valid planner controls / 1568 exact SI rows, 20 typed generated
relations / 30 initialized rows in composed cases; four inconsistent native
staging inventories still refuse. Frozen helpers:

- General `1E8169A584F601B1A7CC93684201102A020B182951021ADFD6ACEFC00C7EB783`.
- Composed `FD296D20855CD5AD653518592573562CECAC4C158A290EF6637CEAB42160FF6E`.
- Single-case composed variant (only manifest-count assertion generalized)
  `F1F741093EC15290944B6450BA1CA636FF0EB84319414E788B987B6D61BCDEF5`.
- History log `24722E3C1736E4362977CBE0F2D4D24806EEC26B5009C54F2C03978CE0365C8E`.

Local gates: 181 engine library + 86 bootstrap tests (one existing ignored),
14 text utilities + 91 metadata-model library tests; Clippy, policy guard,
format and strict OpenSpec pass, no new dependencies or baseline relaxation.

- Engine `671C55D98569023EC4BA4AEAC3D5763A0EA0BD83ED664638C34BBF32845CB2BA`.
- Text/model `D8574D99CD69225D62160553C4E373EC50044C0170F4A4302B61E08D4FD2BEAA`.
- Clippy `2AD6754A07670C6D01F80BAC43CDCD9270706D87983962FC4DE2CCDA85915FFF`.

Full Coverage read-only preflight now passes both previous refusal points.
The next independent blocker is a missing owned Form name on a Report for 27
and on a DocumentJournal for 85. This is a remaining generic owned-descriptor
graph and initial physical/service generation task, not a field name issue.
No claim of full native-free backend lifecycle is made.
