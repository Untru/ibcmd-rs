# Retained unreferenced managed DocumentJournal Forms — 2026-12-04

The Journal's specialized descriptor has its own four-class collection
layout, not the generic reference-owner layout. The exact parent whole-row
reconstruction, complete class/count/Form-ID census, and projection of only
the Form collection ensure that its other properties, registered documents
and inline Columns remain unchanged. The existing first-publication Journal
decoder revalidates the empty DefaultForm/AuxiliaryForm reference contract,
the complete Column and registered Document references, and supplies the
initial direct registry order (Columns then Forms). SQL route hints and the
ordinary stage binder use the same exact declaring collection reader.

## Test-first and verification

The generated small Journal + registered Document + retained inline Column
initial states both compile and plan. Before this change, the new lifecycle
regression failed on the first `Platform83/0->1 SQL route hint`. No existing
source/body or schema expectation was weakened. The independent first
publication expected graphs include an actual typed retained Document text
attribute referenced by the Journal Column.

| Verification | Result |
| --- | --- |
| `cargo test --locked -p ibcmd-config-apply --lib owned_journal_managed_form` | 2 passed; 14 directed shared SQL plans/binder transitions on the two exact profiles and negative nonnil reference/unrelated owner property controls |
| `cargo test --locked -p ibcmd-rs --test integration --no-default-features file_infobase::existing_file_owned_unreferenced_journal_managed_forms_on_both_exact_profiles` | 1 passed; 7 directed public File stages on each exact profile |
| physical adapter policy, strict OpenSpec | pass; unchanged policy baseline |

The SQL proof compares complete Registry, HelpProps and Synonyms bytes after
inflation to the independently generated initial expected effective cache;
the actual retained Column remains ahead of the Form in Registry and no
other relation, schema or DBNames change is admitted. Nonnil owner Form
references (including a pre-existing nonnil ref during an otherwise valid
body edit) and unrelated owner property changes refuse before publication.

The public File test uses a compact Journal and one registered Document.
8.3.27.2214 uses a clean generated generic managed Form; 8.5.1.1529 uses the
public Coverage navigation/dynamic-list Form (including its actual main
table and managed interface compatibility property; the historical native
body is the revision-6 addition witness).
Both execute add, body edit, descriptor flags, restore, absent body,
body restore and member removal solely through the own public CLI with
empty PATH. Exact source XML (apart from derived ConfigDumpInfo), packed
DBNames and unchanged HelpProps/Synonyms, unchanged physical definitions
and application rows, Registry inverse, empty staging and byte-identical
repeat are all tested.

The existing independent native navigation initial reference from 8.5 has
manifest SHA256 `3d2631c6d94b6bbe6ac9755946066c56337e91918d0679c4b684b73ac28ae26a`.
The established raw managed Form witness and the first-publication journal
schema controls are documented in `initial-document-journals-20261203.md`.
No new native source-I/O commands were run. Actual live SQL and nonnil owner
Form-reference semantics remain separate acceptance areas; neither is
claimed by the shared SQL plan test.
