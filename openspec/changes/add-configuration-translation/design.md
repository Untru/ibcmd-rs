# Design

## Inputs and logical context

Keep parsing and writing at the format boundary. Reuse source-tree traversal
and the codecs in `ibcmd-edt` and `ibcmd-xml` where they preserve the fields
under translation. The EDT route keeps its supported project controls. The XML
route accepts a Designer export directly. Existing Rust conversion may be
reused for a route with demonstrated fidelity. The XML workflow requires
neither a separately prepared EDT tree nor an installed EDT.

The engine takes a logical address that includes the owning configuration or
extension, the object and member, the property or module, and the context
required for the lookup. Format adapters attach their physical paths and
source coordinates for diagnostics. For example, a form button and a
metadata command can share a caption and still resolve to different dictionary
entries. Keep pre-translation identities for lookups so renaming an object
does not invalidate a context in the same operation. An ambiguous mapping
produces a diagnostic with both candidates. Preserve original UUIDs, ownership
and extension borrowing relations.

### Source-to-dictionary addresses

The examples below show interface keys for target `ro`. Dictionary paths
are relative to the external project's `src/`. Metadata and form keys
use the canonical field spelling for both formats: for example EDT
`synonym` and Designer `Synonym` both select `Synonym`. The form body
uses its own dictionary. A nested form declaration uses the parent
metadata dictionary.

| Resource or property | EDT source path and location | Designer XML source path and location | Logical path and example contextual key |
| --- | --- | --- | --- |
| Configuration synonym | `src/Configuration/Configuration.mdo`, `synonym` | `Configuration.xml`, `Configuration/Properties/Synonym` | `Configuration/Configuration`, `Synonym` in `Configuration/Configuration_ro.lstr` |
| Catalog synonym | `src/Catalogs/Orders/Orders.mdo`, `synonym` | `Catalogs/Orders.xml`, `Catalog/Properties/Synonym` | `Catalogs/Orders/Orders`, `Synonym` in `Catalogs/Orders/Orders_ro.lstr` |
| Nested form synonym | `src/Catalogs/Orders/Orders.mdo`, `forms` named `Details` | `Catalogs/Orders/Forms/Details.xml`, `Form/Properties/Synonym` | `Catalogs/Orders/Orders`, `Form.Details.Synonym` in `Catalogs/Orders/Orders_ro.lstr` |
| Managed form item or attribute title | `src/Catalogs/Orders/Forms/Details/Form.form`, `items` or `attributes` named `Memo` | `Catalogs/Orders/Forms/Details/Ext/Form.xml`, `ChildItems/*` or `Attributes/Attribute` named `Memo` | `Catalogs/Orders/Forms/Details/Form`, `Item.Memo.Title` or `Attribute.Memo.Title` in `Catalogs/Orders/Forms/Details/Form_ro.lstr` |
| Managed form command title | `src/Catalogs/Orders/Forms/Details/Form.form`, `commands` named `Print` | `Catalogs/Orders/Forms/Details/Ext/Form.xml`, `Commands/Command` named `Print` | `Catalogs/Orders/Forms/Details/Form`, `Command.Print.Title` in `Catalogs/Orders/Forms/Details/Form_ro.lstr` |
| Common command synonym | `src/CommonCommands/Print/Print.mdo`, `synonym` | `CommonCommands/Print.xml`, `CommonCommand/Properties/Synonym` | `CommonCommands/Print/Print`, `Synonym` in `CommonCommands/Print/Print_ro.lstr` |
| Catalog command module | `src/Catalogs/Orders/Commands/Print/CommandModule.bsl` | `Catalogs/Orders/Commands/Print/Ext/CommandModule.bsl` | `Catalogs/Orders/Commands/Print/CommandModule`, literal NStr keys in `Catalogs/Orders/Commands/Print/CommandModule_ro.lstr` |
| Common module NStr | `src/CommonModules/OrderLabels/Module.bsl` | `CommonModules/OrderLabels/Ext/Module.bsl` | `CommonModules/OrderLabels/Module`, `Method.Heading.NStr.Order\ %1.Lines` in `CommonModules/OrderLabels/Module_ro.lstr` |
| Managed form module | `src/Catalogs/Orders/Forms/Details/Module.bsl` | `Catalogs/Orders/Forms/Details/Ext/Form/Module.bsl` | `Catalogs/Orders/Forms/Details/Module`, literal NStr keys in `Catalogs/Orders/Forms/Details/Module_ro.lstr` |

The complete address includes the owner. For example, an extension and
its base may both contain `Catalogs/Orders/Forms/Details/Form`. Each
retains its own owner and reported source path. Lookup tries the extension
owner first, followed by an explicitly supplied base owner. EDT verifies
the base project's Eclipse name against the extension's declared
`Base-Project` when present. The dictionary project can name its owner
with `Parent-Project` in `DT-INF/DEPENDENT.PMF`. The table covers
examples from the [paired address tests](../../../crates/ibcmd-edt/tests/translation_context.rs)
and the [inventory rules](../../../crates/ibcmd-translation/src/inventory.rs).

Model mode reuses the same logical metadata and module paths. For example,
`Catalogs/Orders/Orders_en.trans` can contain `Name` and
`Attribute.SortKey.Name`. A scoped method name uses a key such as
`Method.Заголовок.Name` in `CommonModules/OrderLabels/Module_en.trans`.
See the [paired model tests](../../../crates/ibcmd-translation/tests/model_tree.rs).

The first profile pairs use `xml-2.20` and `edt-2025.2.3-xml-2.20` for
runtime `8.3.27`, and `xml-2.21` and `edt-2025.2.3-xml-2.21` for runtime
`8.5.1`. The installed reference EDT is 2026.1.2.2. Its version identifies
the oracle and does not change the source profile selector. A build takes
the platform selector of the existing CF/CFE compiler. An EDT extension
with a declared `Base-Project` requires an explicit `--base` for archive
building. The build converts supported borrowed metadata to Designer XML.
The translation CLI accepts Designer XML extension inputs directly.
Standalone conversion of a Designer extension to an EDT project is
unsupported.

## Dictionaries and language modes

Read UTF-8 dictionaries, with an optional BOM, using properties-style key
separators, escaping, Unicode escapes and line continuations. Contextual
interface files are `.lstr` and contextual model files are `.trans`.
Annotated `.properties` with `interface` or `model` headers use the same
contextual layouts. Common interface dictionaries are `.lsdict` and common
model dictionaries are `.dict`. The legacy `.nstr` suffix is recognized as
unsupported in this profile. It was not loaded by the measured default EDT
export route after substituting it for `.lstr`.

Search the source owner before an explicitly inherited owner. For each
owner, use the storage order from `read` in
`.settings/translation_storages.yml`, when present. The default is context
before common storage. Within a storage, use the caller's dictionary project
order. Contextual lookup uses the logical resource path and exact property or
method key. Common lookup uses the source value and trims ASCII control/space
characters at its edges. Exact key comparison is the default. Folded lookup
uses per-character case matching as in the reference dictionary index.

Use the first rank with a nonempty value. An explicit empty allows lookup to
continue and is distinguishable from a missing key if nothing resolves. A
whitespace value that survives parsing is nonempty. Distinct nonempty values
at one rank block the affected edit. The default EDT export probe retained
the contextual value and did not reinsert a fallback for the empty context.
The Rust contract defines the fallback explicitly for eligible stores in
its profile. Report dictionary project, path, line and matched key for the
result. Unknown encodings, file headers and storage IDs produce diagnostics.

In interface mode, update the requested language values while retaining
the source language, unrelated translations and identifiers. Handle
metadata text, forms and localized resources according to their typed
representation. Parse supported literal calls to `НСтр/NStr`, retaining other
arguments and validating format placeholders. Apply translations to the
staged copy so sources that store only their primary language can remain in
that form. Document each supported resource type and each treatment of
undeclared languages.

In model mode, parse BSL and resolve supported identifiers before building a
rename plan. Resolve declaration and reference changes together across a
configuration and the supplied extensions. Check target names for collisions
and retain identities. Report a dynamic or unsupported reference where it
can affect the plan. A required reference that cannot be resolved blocks
publication. A text substitution over whole files cannot provide the
required scoping or reference checks.

## CLI, output and validation

`ibcmd-rs translate <tree>` requires `--source-format xml|edt`,
`--source-profile <profile>`, `--mode interface|model`,
`--source-language <code>`, `--target-language <code>` and one or more
`--dictionary-project <dir>` arguments. `--target-language` is repeatable
in interface mode. Model mode accepts one target. `--base <tree>` supplies
the base of a bound extension. Use `--owner` and `--base-owner` to match
explicit dictionary owner names when necessary and repeat `--scope` to
limit logical paths.

Alternatively, `ibcmd-rs translate --translation-profile <id>` resolves
the source, format, language mode, dictionaries, owners and scopes from
a `[[translation]]` section in `ibcmd-rs.toml`. Use repeatable
`--target-language` to select configured targets. Interface mode defaults
to captions and BSL NStr for each target. To select parts explicitly, use
`--interface-parts ro=nstr` with direct arguments or
`interface-parts = { ro = ["nstr"] }` in a saved profile. Model mode has
its own RU-to-EN profile. The CLI, VS Code and MCP reuse saved interface
selections. See the [interface selection requirements](../select-interface-translation-parts/specs/translation-profiles/spec.md).

Choose exactly one action: `--dry-run`, `--output <new-dir>`, or
`--build <new.cf|new.cfe> --platform <version>`. `--json` writes a report
to stdout on success or failure. Failed validation or publication returns
exit code 2. `--strict` treats missing and empty entries and unsupported
resources as blocking. The first CLI action edits one input tree. A base
used for language or reference resolution is read-only. If the model plan
requires editing that base or another project not supplied as writable,
the shared plan reports `publication_blocked` for CLI dry-run and apply
and exposes the same diagnostic to editor and MCP preview. A required
out-of-scope edit also blocks publication. The model planner can evaluate
a configuration and related extensions together in memory. A future CLI
mode exposing several writable trees would need one transaction for
those outputs.

Preview reports addressed edits, skipped resources, missing values and
blocking problems without changing any input or output tree. A missing
translation preserves the existing value and is reported. Strict coverage
makes a missing translation a blocking issue. Malformed input, unsafe
ambiguity, malformed placeholders and unresolved required references block
publication. By default, a change to the placeholder set also blocks publication.
For parity with Language Tool, `--language-tool-placeholders` allows a well-formed
placeholder mismatch in interface mode and exposes the dictionary provenance in
the report. It is incompatible with strict coverage. Stage changes outside the
source, validate the staged result,
then publish it to a new destination. Preserve the existing output on
failure. Use the existing CF/CFE builder and its platform profiles for
packaging. Keep conversion and build commands behaving as before when
translation is disabled.

## Reference and regression tests

Measure Language Tool on generated or clean-room EDT inputs, record the
tool versions and commands, and store the minimal expected semantic results.
Run the corresponding Designer XML input with the same dictionaries and
compare localized values, model symbols and reference targets. Differences
in storage or serialization are evaluated by field. Validate the translated
CF and CFE by re-exporting and by checking a form and a message on a
disposable platform instance. Keep this platform check separate from the
offline CI suite, which runs both formats with fixed synthetic data.

The first profile distinguishes these resource surfaces:

| Surface | Interface localization | Model conversion |
| --- | --- | --- |
| Metadata and forms | Localized synonyms, titles, hints and supported managed form properties | Typed metadata names and their supported bound references |
| BSL | Resource-bound literal `NStr` calls with validated placeholders | RU→EN grammar, platform aliases and measured declaration/reference contexts |
| MXL | Static localized cells at measured row and column coordinates | Unsupported |
| Data composition | Measured field and parameter titles and variant presentations | Unsupported |
| HTML help, graphical schemes, repeated spreadsheet rows with localized content and unmeasured resource types | Report the resource and keep its original content | Unsupported |

The platform gate requires native re-export of each accepted CF/CFE profile.
An unsupported or ambiguous representation has a reported source location.
