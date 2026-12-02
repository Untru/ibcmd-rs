# Initial filter member and index parity

Both native profiles, 8.3.27.2214 and 8.5.1.1529, independently created,
imported and applied clean-room filter/member controls. The candidate planner
consumes their immutable pre-apply stage, not the applied oracle. The comparison
checks the physical DBSchema, all sixteen inflated SI rows, DBNames and its
publication transition, promotion, and generated records. No application
descriptors or database snapshots are committed.

| Native control | Cases | Native manifest SHA-256 |
|---|---:|---|
| Existing content, 27 | 1 | `7E89BAA7CBCB4E19DA5EE50EAB18965E6113D3A222276FF1FFD15FAF95D2542E` |
| Existing content, 85 | 1 | `DE0BECE6F2D8BD7E1AFD165737F3DF95B9B42A9C98CF4A4CEBFBF1B98D08643F` |
| Mixed main/section, pre-indexed | 4 | `CBC18C8241A52FF0FFC1E34252D717C849747155986A3E10EEDD6FC008372B48` |
| Document ByField ordering | 2 | `6ECCD756060EA81883CDFE1A7414AB374BFC67B50EC862BAE95EBD5F4477641F` |
| Hierarchical and subordinate catalogs | 4 | `FBC6900A64413DA4EDC9E40EA26FE1AC83D0419119D8B8C4FAEB2645AF565A74` |
| Member union, 27 | 1 | `5ED51D82FCDE8D6DFEEA78A1037126CC39A0BE828D50D4C7370ADC3039887817` |
| Member union, 85 | 1 | `8BB70ACBAB6171EF0CE6F17C7515C6BBF7265304D68FC635788B52C0704781AA` |
| Filter union, 27 | 1 | `F7389512B723BF500CD91160144D95F6EBC7033395FE825EEA1729E2F15AA11C` |
| Filter union, 85 | 1 | `E6AD947355A28FEDDD544936CC627A7EBF4353EE8B009CE504BAFB8732AC8D8E` |

All **16/16** physical-content cases exact; prior 42 valid controls and two
invalid counts unchanged (27 report sets byte-identical), including eight typed
relations and twelve initial rows. The two previous nonempty-content refusals
are replaced by exact successful results among the sixteen new cases. Total
58/58 valid planner controls, 928 exact SI rows. Frozen comparison helper hashes:

- General `D9BD3AF4C5172AFFDB39EF4F8922D12683DA7292AE535502E4051649A4AF4BF5`.
- Composed `88B2079FE6E1855128720915A199FBA0505EB778E437D2EBC52462726E47A0D4`.
- Complete replay log `11989A2EA984AEC65E0E71C49F053CDB6188D74E8701DC0049D02534CB8497B4`.

Red: permanent `filter_content_declares_main_and_tabular_indexes_once` failed
on the base with `nonempty filter criterion content requires a physical index
plan` (log `62856EF7DE7A4ADCE399B1B7B0250A9B33FCC23A61CDA9AE710E7EA235BE4F8D`).
Green: same test on both profiles, one document ByField allocation even when
two criteria reference that member; the catalog index is plain unique, section
index nonunique. Invalid incompatible and non-member content refuse.

- `cargo test --locked -j1 -p ibcmd-restructure-engine --test bootstrap --lib`:
  79 bootstrap and 181 engine library tests pass, 1 existing ignored.
  Log `13BD35833878EBDE9B22B33C5F09F82C6866497D557A9CB9D102C94C5284095D`.
- `cargo clippy --locked -j1 -p ibcmd-restructure-engine --all-targets -- -D warnings`: pass.
  Log `7391F1C24D6D526FD732C88CED1641042C7EC4310353B41F68FFCAE52999FD6B`.
- Physical adapter policy guard, format and pinned strict OpenSpec pass.

These measurements are initial planner parity, not a claim that every
configuration or backend executor has passed the full native-free lifecycle.
Other member families, standard fields and derived/unknown patterns remain
open until supported by the same closed physical plan and evidence.
