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

The standard section synonym survived with empty language even on a full
chart descriptor and with the standard Russian caption. The reported loss
of a nonempty translation was not reproduced. A spreadsheet cell with an
empty language and nonempty text survived on all three builds.

The change covers CF bootstrap and import into an empty file infobase.
Existing-target patches, other metadata families, spreadsheet bodies and
export retain their prior behavior. These measurements cover native import
only. No Rust binary was built or compared for this change.
