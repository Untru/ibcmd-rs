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

Specify supported EDT and XML profiles as pairs. Existing conversion profiles
are starting points for fixtures. The version of the EDT installation used
to measure Language Tool is recorded separately and does not by itself
qualify an ibcmd-rs input profile.

## Dictionaries and language modes

Read external projects from an explicitly ordered list. Classify common
entries, contextual entries and resource-bound translations. For each
supported profile, specify the encodings, escaping, case rules, key matching,
meaning of an empty value and storage precedence once the reference cases
are measured. Keep missing entries, explicit empty entries, ambiguous
entries and invalid input distinguishable. Store provenance as the
dictionary project and file, logical key and matched scope. Identical input
produces the same ordering and decisions. An unknown format is reported
explicitly.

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

The intended entry point is `ibcmd-rs translate`. It accepts the input tree,
a source format and profile, the mode, source and target languages, and one
or more dictionary project paths in lookup order. Interface mode supports
multiple target languages and model mode accepts one target language.
Use the repository's existing format and profile vocabulary. Examples of
the proposed translation arguments are `--mode interface`,
`--source-language en`, `--target-language ro` and repeatable
`--dictionary-project <dir>`. The command contract includes `--dry-run`,
`--output <dir>`, a JSON report and strict coverage. Output for a supplied
configuration and its extensions must have a single publication boundary.
The build workflow uses the same translation engine and its result.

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

The release matrix distinguishes localization from model conversion and lists
verified format profiles and resource types. An unverified resource type is
reported with its location. Creating an apparently translated output from
an unknown writer representation risks dropping properties, while a
closed record of supported fields makes that failure visible.
