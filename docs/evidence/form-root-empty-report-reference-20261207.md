# Empty report-root references on an ordinary Form patch (#844)

The exact combined candidate `3f2634b` failed the workspace unit suite in
`ibcmd-metadata-blob::tests::packs_form_body_xml_report_result_and_details_data_refs`
(236 passed, 1 failed). The existing legacy root-59 fixture uses the already
measured empty report-reference value `{"#",11cfd3e0-86f8-4480-aaa5-dc6a6ccac689,{0,""}}`
for ReportResult and DetailsData. The 8.5 root writer also emits this exact
empty representation for the three report references in its measured report
state (`add_report_state`); it is not a new guessed value.

The complete-extent reference reader admits only that exact empty payload or
the previously admitted single canonical reference `{1,{id},""}`, with the
same exact marker and UUID. An absent XML property does not discard a stored
empty sentinel. An explicit valid reference replaces it. The three reference
keys are named by the root schema. Outer or inner extra members, nonempty
tails, and a different type UUID are refused before any replacement; unknown
legacy fragments keep the existing complete-inventory guard.

The added `ordinary_report_patch_preserves_empty_references_and_allows_explicit_replacement`
regression first failed on uncorrected production with `cannot read stored
Form root defaults`. On the corrected code it covers each of keys 5, 6 and 20
for XML 2.20 and 2.21: omission retains the complete empty tuple, explicit
source replaces it, and all four malformed empty controls refuse. The legacy
root-59 helper test additionally verifies explicit replacement of the empty
tuple and byte-identical refusal for malformed stored values. Native tuple
line breaks are ignored only when comparing the test's complete result (the
references contain no source text); production still parses complete tuples.

Checked on the corrected source:

- `cargo test --locked -p ibcmd-form-writer -p ibcmd-metadata-blob --lib --no-fail-fast`:
  111 form-writer + 237 metadata-blob tests passed, 0 failed, 1 existing ignored.
- Physical adapter guard passed without a baseline update.
- `cargo fmt -p ibcmd-form-writer -- --check` passed.
- `cargo clippy --locked -p ibcmd-form-writer -p ibcmd-metadata-blob --all-targets -- -D warnings` passed.

This is generated/local fixture evidence, not a newly measured live SQL or
platform roundtrip. The exact batch's full workspace and required CI still
apply; no relaxation of the gate or of other stored root cohorts is intended.
