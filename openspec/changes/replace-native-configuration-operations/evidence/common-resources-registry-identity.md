# Initial registry identity admission — independent review follow-up

The independent review of `01af8ad6d3de2f3bb6ab48683bb6b720dd70e091`
found two P1 defects: syntactically valid stored metadata could supply an invalid
object identifier or malformed synonym language codes, and initial publication
would return a plan whose generated registry was malformed. The same legacy
CommonModule path reproduced both defects. These are identity-domain checks,
not a reason to escape invalid names as display text.

The fix validates every initial `NewRecord`, including root, previously admitted
families and members, before rendering the registry. The shared Unicode object
identifier predicate moves unchanged from the external-object header reader to
`ibcmd_xml::metadata::identity`; that reader delegates to the same predicate.
A name starts with a Unicode letter or underscore and continues with Unicode
letters, numbers or underscores. It gains no ASCII or byte-length restriction.

Synonym codes must be nonempty, exact-case unique and have a safe native/
BCP47-compatible lexical spelling: an alphabetic primary token and nonempty
alphanumeric subtags separated by hyphens or legacy underscores. No known-code
registry, primary-token length, subtag length or subtag-count cap is imposed.
Private and long custom tags remain admissible. This is not a strict BCP47
semantic validator or a database-locale parser. Display text retains Unicode,
quotes and XML special characters. The translation dictionary's separate
2–3-character primary-language rule is unchanged and is not imposed here.

The generated complete registry is also checked by the shared strict brace
parser and existing typed SI reader before being returned. The incremental SI
renderer and its callers are unchanged. There are no new dependencies, schema
JSON changes, native processes, native cache directories or policy-baseline
changes in this correction.

## Failing-first and positive evidence

The permanent tests mutate only a stored header and prove exact strict brace
serialization/parse equality before invoking the old production planner.
The captured test-only checkpoint has unchanged production `01af8ad6`:

* Five invalid names × three resources and the old CommonModule × two profiles:
  all 40 bad inputs were admitted before the fix.
* Eight malformed/empty/duplicate language-code sets × the same four cases ×
  two profiles: all 64 bad inputs were admitted before the fix.
* The valid Unicode-name, quoted-display, private-tag and long-tag test already
  passed on that old production. It compares the complete generated registry
  against an independently constructed expected wire record and unchanged
  surrounding bytes for all eight profile/family combinations.

The first compile attempt hit Windows `os1455` mapping libtest under system
commit pressure and is retained as a resource failure, not a RED assertion.
After pressure eased, the one-job F-target run produced the correct assertion
failures above: one positive test passed, two required-refusal tests failed.
The identical tests pass after the shared initial-admission fix.

| Executed check | Result |
| --- | --- |
| `cargo test --locked -j 1 -p ibcmd-restructure-engine --test bootstrap registry_identity::` before/after | 1 pass + 2 correct failures → all 3 pass |
| `cargo test --locked -j 1 -p ibcmd-xml -p ibcmd-metadata-model -p ibcmd-restructure-engine` | 715 passed, 2 existing ignored |
| `cargo clippy --locked -j 1 -p ibcmd-xml -p ibcmd-metadata-model -p ibcmd-restructure-engine --all-targets -- -D warnings` | PASS |
| Actual existing external-header module tests via a small F rustc harness | all 10 pass; uses the actual production file and unchanged real UUID helper; no full root build claimed |
| Unchanged independent review `replay.rs` and `other-families.rs`, freshly linked to corrected rlibs and run with empty PATH | all 22 independent corrupt-input probes refused |
| Same independent six saved native cases | 96/96 complete SI rows and 12/12 original wire DBSchema/DBNames rows exact; promotion and assets unchanged |
| Physical-adapter policy; pinned OpenSpec 1.6 strict validation; complete formatting check | PASS |

All compilation for this follow-up uses the existing isolated F portable target,
one Cargo job and F TEMP/TMP after checking available virtual-memory headroom.
No E target build or cleanup is performed. The legacy harness reads a previously
verified own dependency artifact; it does not build the root package or fake
its helper behavior. Original native snapshots are only read. Independent
review source files and their original results remain untouched.

The immutable correction manifest SHA-256 is
`b6a7c96a6a8c9a933fe2894af6d9c051e7fac37a1ca425eafb9b02638ff7f4b9`.
It binds the exact test-only checkpoint, assertion RED/GREEN, source hashes,
executables and checks. The initial review report SHA-256 is
`84d478f49b05cd27290f6aef32d5e4b35124325d343bce647aed3030928b273a`.

This is a correction to the bounded initial-resource component. Independent
re-review, clean integrated candidate CLI acceptance, GC/help-index work and
other unimplemented families remain separate gates; no full #817 completion
or whole-FILES parity is claimed.
