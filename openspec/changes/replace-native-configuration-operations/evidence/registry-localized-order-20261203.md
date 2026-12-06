# Registry language order (2026-12-03)

Initial and existing publication must retain the sequence of localized synonym
pairs from each stored metadata descriptor. Sorting by language code changes
the `1a621f0f-5568-4183-bd9f-f6ef670e7090.si` registry even when all displayed
strings are unchanged.

Independent read-only comparison of 34 retained initial-apply controls found
20 multilingual records. All 20 have the same complete language sequence in
the staged descriptor and the platform's published registry. Import script
variant and platform version do not determine that sequence:

| Generated control | 8.3.27.2214 + 8.5.1.1529 | Descriptor and native registry |
| --- | ---: | --- |
| Help titles, English/Russian script variants | 12 records | `ru, en` |
| Help grammar | 2 records | `ru, en, de` |
| Integration and presentations | 6 records | `en, ru` |

Immutable native control manifest SHA-256 (English/Russian script in order
for each platform, then grammar and integration in platform order):

- `c73352b0844652ca887e7328812440f789f2bb893641b849874a8f10cac33f88`
- `f7af28481732da953522be1ca221a8e39bbd844304299fadb12a85b8fffe22b3`
- `b8ee716db89931e27fe68f79ca3ea1c60409303a72f344cebffd3b6542f4b2c8`
- `05799e6282d52e9cb5dae015fa2a0bdd02213b6df66a4de9b0db399aad0df665`
- `d37f7737ed5708ebc5e317bf5e4c2486fe20dbf7e30688a94d298b333cdd7e68`
- `539407b3e466839552aabcc6bf6938d4af216415f9d14890bdba8bad913652e1`
- `2e85732a115a043981c6fbf49fde546810da5b140f84c56779c1f2e893c01b61`
- `f61f370c30503fc4aa05589b72748c3474d5e28de5ffe5c457cb0e9fc124c7b9`

Read-only extraction joined the staged `CONFIGSAVE` descriptor UUID to its
registry record, inflated the complete descriptor, and compared the localized
pair order. There is no fixed Russian-first or lexical ordering rule. The same
order is required for a staged change to an existing descriptor: four native
File existing-publication controls previously published `ru, en`, while the
candidate incorrectly rendered `en, ru`. Test `synonym_blocks_preserve_native_descriptor_language_order`
reproduces the failure; the Unicode/quoted-text and MSSQL synonym tests assert
the authored order while preserving quote escaping.

## Existing publication regression

The portable planner was exercised on 28 separate disposable File copies
from saved native staged and applied snapshots (both platform profiles). The
helper used the candidate libraries with PATH empty and platform discovery
variables removed. The original stage and native applied hashes were checked
before and after every case.

- Candidate helper SHA-256: `b3eb15a3b9ad593c5ad54ca18d8af840f2bed3436a6320ebd20c7c29acbd205b`.
- 26/28 cases now agree byte-for-byte on DBNames + all 16 SI, DBSchema,
  CONFIG and six inflated HelpSearch master streams. All 26 retain the exact
  pre-apply backup and repeat as no-op. This includes all four previously
  mismatching registry phases and four additional default-language restoration
  phases. Common exact receipt SHA-256:
  `1eb4f007082ab3be06acbcf1bd414c10d6ef5c9503a1ebf9f0486d9449b660cb`.
- Two existing-Help body deletion cases still refuse S1 (not a registry
  discrepancy; separate asset lifecycle work). No acceptance claim for them.
- Engine lib: 190 passed, 1 historical ignored; bootstrap: 191 passed;
  config-apply lib: 282 passed, 13 existing ignored; File snapshot: 31 passed.

The complete 214-case previously frozen initial-publication replay (unchanged
stage and applied hashes, same schema, DBNames, all sixteen SI and CONFIG
promotion) passed **214/214**, rather than only the multilingual cases. Replay
helper SHA-256 `6c9c9060707a9fc1240141458f5bf13f03d029852c578623778bfd00f1de30b9`;
aggregate receipt SHA-256
`60a41c4136b250bb721a346e963c4caba0dfe03827f0519a964a232d7d77769b`.
