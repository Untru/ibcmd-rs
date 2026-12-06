# Empty initial HelpSearch files

The native initial publication is not a promotion-only copy. The independent
214-control File corpus replayed at `e4cb6812` contains no populated help bodies
but exhibits two distinct native Files states. Among the saved native
`applied-rows.json` records (both target builds):

| Applied configuration logical rows | Native help-index rows |
| --- | --- |
| 6, 7, 8, 9, 11, 12, 19 (40 controls) | none |
| 22–84 (174 controls) | three per configured language |

86 controls use the English configuration language, and 88 the Russian one.
All 522 individual compressed payloads are exactly `03 00`, a complete empty
raw-DEFLATE stream. Filenames are `userDocs_<LanguageCode>.bin`,
`userPostings_<LanguageCode>.bin`, `userVocabulary_<LanguageCode>.bin`.
This agrees with the measured long-path trigger (>20 staged rows) in
`docs/apply/native-apply-trace.md` §6.4. It is not a quota or a restriction on
ordinary configuration input. The initial planner retains short-path absence,
and publishes the three measured streams on the long path with no help asset.
It obtains language codes from decoded staged Language descriptors, not base
collation, application locale, or an assumed default language. `Files` updates
use the existing shared plan publication/physical recovery boundary.

The regression generates compact descriptor/module-only configurations on both
XML profiles around the threshold. RED expected three index rows but received
zero; GREEN checks their exact names and compressed payloads, and verifies no
rows on the short path. All 183 bootstrap tests, 59 restructure library tests,
Clippy and the unchanged physical policy guard passed.

This component does **not** write empty index files over a populated help
configuration as a substitute for indexing: the latter remains explicitly
reported as an unfinished help-search rebuilding obligation. Full index
derivation, including the native version fingerprint/URL/text/posting rules,
language variants, update/recovery and actual search acceptance, needs the
separate measured implementation.
