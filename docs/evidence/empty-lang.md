# Localized strings on fresh XML import (#1646)

Native `ibcmd` 8.3.27.2214, 8.5.1.1621 and 8.5.4.2145 produced the same
result on synthetic Designer XML 2.20 in compatibility mode 8.3.27.
Each input used a new file infobase, its own data directory and locale ru_RU.

```text
ibcmd infobase create --create-database --locale=ru_RU --import=tree --apply --force --db-path=db --data=data
ibcmd infobase config export --db-path=db --data=data out
ibcmd infobase config save --db --db-path=db --data=data saved.cf
```

Each run placed distinct markers at 38 locations. The table counts items
per build across all locations. The XML pairs were checked against the
inflated CF members, including the nested pairs in the managed form body.

| Input per location, in order | XML items | Saved descriptor example |
| --- | ---: | --- |
| Empty language, A | 38 | `{1,"","A"}` |
| Empty language, A then ru, B | 76 | `{2,"","A","ru","B"}` |
| Undeclared zz, A | 38 | `{1,"zz","A"}` |
| ru, empty content | 0 | `{0}` |
| ru, A then ru, B | 76 | `{2,"ru","A","ru","B"}` |
| ru, A | 38 | `{1,"ru","A"}` |
| Whitespace-only language, A | 38 | `{1,"","A"}` |

The 37 descriptor properties were the configuration synonym, catalog and
chart of accounts synonyms and their four object/list presentations and
explanations, enum synonym, both list presentations, explanation and value
synonym, common form synonym, extended presentation and explanation, and
synonym plus tooltip on each of the following objects.

- Catalog attribute, tabular section, section attribute and owned command
- Common command
- Chart standard attribute, standard tabular section and its standard attribute

The 38th property was the managed common form's root title. With empty
content, all 37 descriptor translations disappeared and the form lost
its title pair. A single space in content survived. Both self-closing and
paired empty content elements disappeared. Mixed controls on 8.3.27 also
kept the populated sibling before or after an empty translation.

With one chart of accounts, the standard section synonym survived even
with the standard Russian caption and an empty language. A spreadsheet
cell with an empty language and nonempty text survived on all three builds.

## Multiple charts of accounts

In a large configuration, the supplier and native 8.3.27.2214 reimport
CFs differed in exactly one place in the affected chart's inflated row.
The `ExtDimensionTypes` synonym changed from one populated pair with an
empty language to `{0}`. The rest of the row, including all four section
attributes, was identical. The other two charts had empty synonyms in
the original XML.

The same chart descriptor with stub references, Russian and English,
Russian script and default language, and compatibility 8.3.27 retained
the pair in isolation. With two more charts with empty synonyms, all
three received the populated pair. Adding only whitespace before the
properties of one empty chart produced three empty synonyms. The affected
descriptor was byte-identical in both runs.

For a clean-room repeat, three charts had zero extra dimensions and one
configuration language (ru). Chart A had `{1,"","One"}`, B and C had
`{0}`. Every run used the same five XML files and the commands above.
The exported pairs agreed with all three inflated CF rows in each run.

| Native build | A only, as supplied | All three populated | All three empty |
| --- | ---: | ---: | ---: |
| 8.3.27.2214 | 0 | 5 | 1 |
| 8.5.1.1621 | 4 | 0 | 0 |
| 8.5.4.2145 | 4 | 0 | 0 |

The input SHA-256 was
`4606fbef6ecd96f09205df64df12511df73825a45277259432db7e59a4540ebc`
(sorted relative paths with forward slashes, each in UTF-8 followed by
a zero byte and the file bytes). On 8.3.27 the opposite outcomes differed
only at the synonym in each of the three rows.

Two charts sufficed on 8.3.27. An empty synonym replaced a populated one
even without apply (`config save` without `--db`). Two distinct ru captions
also became one. In that control the section comment, tooltip and fill
check followed the same chart, while the standard attribute synonyms
remained distinct. The two-chart fixture in
`fresh_charts_keep_separate_section_synonyms` produced two populated
synonyms on 8.3.27 and retained the input pair and empty synonym on both
8.5 builds.

No input-only rule selects the winning chart on 8.3.27. Fresh XML 2.20
imports retain each chart's own translations and report
`chart_section_synonym_conflict` once when explicit section synonyms
differ after normalization. This warning identifies a native parity risk.
It does not relax verification or change the stored rows. Differences in
section comments, tooltips or fill checks alone do not trigger the warning.
The two-chart control showed these properties moving with the synonym.
It did not isolate their behavior when both synonyms were identical.

The change covers CF bootstrap and import into an empty file infobase.
Existing-target patches, other metadata families, spreadsheet bodies and
export retain their prior behavior. These measurements cover native import
only. No Rust binary was built or compared for this change.
