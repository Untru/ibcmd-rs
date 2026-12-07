# Standalone ordinary configuration import output (#831)

Base `16b1fdeebbb026742bbf2de1cb6ca5bfefa877f7`. Implementation
`ffa6750a684288fd0f4642c06c339e52fc3f3721`. The tested staged tree was
`da82aea041f141847f98a4e741d8c8baf5c87e23`; the implementation commit changes
only the OpenSpec task checkboxes relative to that tree. The iter product
binary reported `ibcmd-rs 0.9.0` and SHA-256
`2D459827D497FB75C5D642BD32C6F02EB1CC3082D0A1DB55F4109D161E25FA74`.

The retained native command/provenance is documented in
`docs/import/evidence/sql2019-native-cf-twin-20261201.md`. No new native
invocation occurred. The test inputs are the committed empty File XML
fixtures for the exact 8.3.27/8.5.1 dialects and the public retained ordinary
CF `tests/fixtures/external/home_page/two_variable/input.cf` (SHA-256
`f2a236f7babbc194655e903e24f7686d25dc368ec6c4d0dd61af047b8db8b86a`).

| Own command sequence | 8.3.27.2214 | 8.5.1.1529 |
| --- | ---: | ---: |
| Empty XML → `import --out` → `export --file` | 2/2 content files | 2/2 content files |
| Retained CF → `export --file` → `import --out` → `export --file` | 10/10 content files | 10/10 content files |

Each returned tree separately includes the generated `ConfigDumpInfo.xml`.
All 24 content files are byte-identical to their admitted input, with no
missing or extra content. The two empty-source controls exercise long and
short output options, directory and root XML paths, and an existing invalid
File-context sentinel plus absent `--data`: the context files stay identical,
and no data directory is created. The new separate JSON report binds counts
and output length. The repeat refuses an existing CF and preserves its bytes.

Commands, with `PATH` emptied in the child integration harness:

- `cargo test --locked --profile iter -p ibcmd-rs --test integration dropin_cli::config_import_out_builds_ordinary_cf_without_accessing_context --no-default-features` — RED before implementation: `Параметр --out ... не поддерживается`.
- `cargo test --locked --profile iter -p ibcmd-rs --test integration dropin_cli:: --no-default-features` — 28/28 at the implementation before adding the nonempty case; includes the new two-profile and refusal tests.
- `cargo test --locked --profile iter -p ibcmd-rs --test integration dropin_cli::config_import_out_rebuilds_nonempty_cf_trees_on_both_profiles --no-default-features` — 1/1, both profiles.
- `cargo test --locked --profile iter -p ibcmd-cf changed_source_preimage_refuses_before_link_and_cleans_owned_temporary` — 1/1, both container revisions; a failed final preimage check leaves no destination or temporary file.
- `cargo test --locked --profile iter -p ibcmd-rs --lib dropin::extension_first_install::tests --no-default-features` — 7/7, shared source custody regression.
- Strict OpenSpec and physical-adapter guard plus self-test — PASS.

Extra unconsumed source, source/output/report/scratch overlap, wrong XML
dialect, unchecked mode and research substitution all fail with the original
tree unchanged. Every test scratch directory was checked empty and removed
after its cycle. The ordinary CF file command does not establish a server,
CFE, EPF/ERF, EDT or complete arbitrary metadata-family lifecycle. #831
remains open for those routes.

## Final correction after independent review

Code/evidence checkpoint `a127f40adace6d99c2af83f9422b9ddd9d7f36d6`, tree
`f32840a0f1ff0bf6daecf406669b3141615b109b`; the tested iter CLI hash is
`9C9EDC28760FDA533D830CA953D2D01D8020346C44015E29959F3A6F9933B24D`.
The nonempty retained-CF controls now also include unmodified root Git
control entries (directory on 27, worktree marker file on 85). Using the
previous strict source admission reproduced RED `hidden source path is not
ordinary metadata`; the explicit Git-only classification passes both cases.

- Complete `dropin_cli::` integration rerun — 29/29 PASS, including all four
  profile/source cells and their unchanged source/output negatives.
- Root library `dropin::import_out::tests`,
  `mssql::stage_guard::tests::strict_source_proof`, and
  `dropin::extension_first_install::tests` — 9/9 PASS. Four XML pairs and one
  invalid UTF-8 text pair that the diagnostic comparator considers equal
  are rejected by the strict source comparator; formatting-only XML and
  strict UTF-8 BOM/line-end controls pass. A real prepared report collision
  before the CF link refuses with no destination or temporary CF; a report
  collision after commitment leaves the valid CF and foreign report exactly
  unchanged and reports a successful CF with an explicit warning.

All test temporary directories were checked empty and removed after every
cycle. The repository's previous scoped issue closures were reconciled in
`tasks.md` using their corresponding accepted live evidence; no new broad
issue closure is claimed by the checklist reconciliation.
