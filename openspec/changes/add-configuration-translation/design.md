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

The first profile pairs use `xml-2.20` and `edt-2025.2.3-xml-2.20` for
runtime `8.3.27`, and `xml-2.21` and `edt-2025.2.3-xml-2.21` for runtime
`8.5.1`. The installed reference EDT is 2026.1.2.2. Its version identifies
the oracle and does not change the source profile selector. A build takes
the platform selector of the existing CF/CFE compiler. Rebuilding an EDT
extension with borrowed metadata additionally requires a typed conversion
of that metadata to Designer XML.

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

Choose exactly one action: `--dry-run`, `--output <new-dir>`, or
`--build <new.cf|new.cfe> --platform <version>`. `--json` writes a report
to stdout on success or failure. Failed validation or publication returns
exit code 2. `--strict` treats missing and empty entries and unsupported
resources as blocking. The first CLI action edits one input tree. A base
used for language or reference resolution is read-only. If the model plan
requires editing that base or another project not supplied as writable,
the CLI refuses publication. The downstream model planner may evaluate
several related writable trees together. Any future CLI mode exposing
that aggregate must publish all of its outputs as one transaction.

Preview reports addressed edits, skipped resources, missing values and
blocking problems without changing any input or output tree. A missing
translation preserves the existing value and is reported. Strict coverage
makes a missing translation a blocking issue. Malformed input, unsafe
ambiguity, invalid placeholders and unresolved required references block
publication. Stage changes outside the source, validate the staged result,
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
