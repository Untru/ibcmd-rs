# Language Tool reference notes for #783

## Inspected artifacts

The Eclipse bundle registry for the installed EDT 2026.1 includes the following
Language Tool components. The list identifies the reference build for these
observations. It does not define an ibcmd-rs input profile.

| Bundle | Version | Role inspected |
| --- | --- | --- |
| `com.e1c.langtool` | `2.1.3.v202607090722` | Dictionary and context storage |
| `com.e1c.langtool.v8.dt.translator` | `2.0.100.v202607090722` | Translation provider for an EDT project |
| `com.e1c.langtool.v8.dt.bsl.i18n` | `2.0.100.v202607090722` | Module preprocessing and resource keys for `NStr` |
| `com.e1c.langtool.v8.dt.cli.api.impl` | `1.1.302.v202607090722` | Language Tool CLI commands |

Use `javap -p -c -constants -classpath <core-bundle.jar> <class>` locally to
reproduce these observations. The command uses the installed reference
bundle. The repository stores the observations and fixture expectations.

| Class in `com.e1c.langtool` | Observed behavior or constant |
| --- | --- |
| `internal.storage.DictionaryFileStorageProvider` | Uses the `common` segment and the `.dict` extension. |
| `internal.storage.ContextFileStorageProvider` | Uses the `trans` segment and the `.properties` extension. |
| `internal.storage.StorageSettingsManager` | Uses `.settings/translation_storages.yml` and a storage-order setting. |
| `storage.dictionary.DictionaryFormatFactory` | Recognizes `dict`, `dict-regex` and `po` as format identifiers. The file grammar and profile support require separate fixtures. |
| `internal.storage.ProjectTranslationReader` and `common.StringUtils` | The inspected lookup walks the configured storage list, checks storage eligibility for the feature and the requested storage types, and returns the first nonempty value. A null or zero-length value does not terminate this lookup. Whitespace alone is nonempty at this point. The file readers may normalize stored data before this method sees it. |

On an isolated EDT workspace, `1cedtcli -data <workspace> -command help`
listed `lt:list-storages`, `lt:generate-strings`,
`lt:import-language-projects`, `lt:convert-language-project`,
`lt:convert-languages` and `lt:synchronize`. A subsequent help script
completed with exit 0 on EDT build `2026.1.2.2` with Java `17.0.16`.
`lt:list-storages` accepts one EDT project and optional external language
projects. `lt:generate-strings` provides separate switches for model and
interface collection and names the target storage by ID. These probes verify
command registration and argument availability.

A smoke probe imported a copy of the repository's
`tests/fixtures/file-infobase/tiny-xml` Designer fixture into the isolated
EDT workspace, then queried the storages. Run these commands in one EDT
session with the fixture copy at `<fixture>`:

```text
import --configuration-files "<fixture>" --project-name TranslationReference --version 8.3.27 --build true
lt:list-storages --project-name TranslationReference
```

The script exited with code 0. Its output listed `context:interface`,
`context:model`, `dictionary:common-camelcase`, `dictionary:common` and
`dictionary:common-interface`. This list confirms the available storage
IDs for the project. It does not measure lookup precedence or an applied
translation. The paired translation and rebuild measurements remain open in
`tasks.md`.

## Paired measurement cases

Start with an EDT project and a Designer XML dump of the same configuration
and extension. Include a managed form and module, and keep translations in
an external project. Capture resolved values and logical addresses from
each mode and retain only minimal synthetic evidence.

| Case | Controlled inputs | Record |
| --- | --- | --- |
| Storage precedence | Different values for one key in two eligible storages, then reverse the configured order | Selected value and selected storage |
| Empty and missing | An empty entry followed by a populated entry, a whitespace value, and a missing entry | Parsed form, fallback and final property or call behavior |
| Case and escaping | Keys that differ only by case, literal Cyrillic and escaped values | Selected entry with the relevant project setting and decoded value |
| Context | Two identical labels in different objects and same-named module resources under different owners | Source path, logical address and selected entry for each format |
| Resource storage | One external `.lstr` entry and one external `.nstr` entry with a format placeholder | Resource key, source value, translated value and unaffected languages |
| Model conversion | A reference that crosses into an extension and a same-scope rename collision | Target symbols, preserved identities and surfaced diagnostics |

[Language Tool scenarios](https://its.1c.ru/db/content/edtplugins/src/topics/t000004.html) ·
[EDT CLI script and command reference](https://edt.1c.ru/dev/ru/docs/plugins/dev/cli-script/)
