# Existing typed Template copy admission

Issue #817, component of B2.4. Code commit
`077c92d98fffb25b41fcab96265c00611b80e9e7`.

The preceding Source import/repack fix reaches application of the existing
high-expansion template, but the common portable checker refused
`CommonTemplate` with `copy body has no typed source-asset route`. The permanent
failing-first `existing_template_copy_gate_accepts_complete_high_expansion_text`
reproduced that exact refusal using public generated metadata and a compact
clean-room Catalog-owned Template companion on the two target profiles.

## Scope and evidence

The existing [resource bootstrap evidence](initial-template-bodies-core-20261202.md)
binds stored template descriptor/body codecs to independently measured native
first publications; existing MSSQL copy-role parity is documented in
`docs/apply/own-apply.md`. Neither is a claim that every existing publication
mode has been remeasured. This increment admits the **retained, ordinary
nonstructural** body transition only:

* Resolve the actual root and complete declared/owned descriptor graph, exact
  type and UUID, name and complete parent-identity ancestry. Reconstruct the
  typed native CommonTemplate/owned Template descriptor exactly; don't infer
  a template from its physical suffix or a version ID.
* Use the existing schema-owned template body route. Require old/effective
  binding equality and both body/version memberships. Changed physical parts
  require distinct non-nil versions. Byte-identical retained bodies do not
  introduce new payload framing; a changed owner/type is still refused.
* Verify both packed body streams with the existing native resource codecs.
  `TextDocument` uses the complete Source raw-text verifier without a fixed
  expansion ratio; the other previously measured codecs retain their existing
  framing and reference checks, including DCS StyleItem references from the
  closed generation graph. Unimplemented body codecs remain refused; no
  generic suffix or raw copy fallback was introduced.
* File/PostgreSQL share the held snapshot check. MSSQL ordinary planning reads
  the complete declared template-name census from the same selected descriptor
  inputs as its existing Help/Role guard. It reads the staged parts/absences
  and only required active bodies, validates complete multipart and version
  facts, and binds those exact physical preimages under the exclusive
  transaction. Ordinary body changes cannot ride an unmeasured structural,
  lifecycle or active-history route. Existing new/removed-object handlers
  remain separate. No additional 8.5.1.1529 SQL capability was declared.

The permanent fixture contains a BOM-prefixed 2,430,003-byte text body.
Both profiles and both template owner families admit small → high-expansion
and high-expansion → small edits, exact unchanged frames, and multipart input.
Truncated/trailing DEFLATE in either generation, wrong kind/suffix/owner,
changed type, same-name reparenting to a different Catalog UUID, changed
version without a body, reused version, absent preimage, missing part,
mixed structural/history scope and incomplete selected guard all refuse.
The SQL guard test retains the exact staged absence of the other template.

## Local verification

- `cargo test --locked -p ibcmd-config-apply --lib template_tests -- --nocapture`:
  3 passed, both profiles per case.
- `cargo test --locked -p ibcmd-config-apply --lib`: 331 passed, 14 historical
  ignored.
- `cargo test --locked -p ibcmd-restructure-engine --test bootstrap`: 202 passed.
- `cargo test --locked -p ibcmd-metadata-model --lib`: 112 passed.
- `cargo clippy --locked -p ibcmd-config-apply -p ibcmd-restructure-engine -p
  ibcmd-metadata-model --lib -- -D warnings`: passed.
- Formatting, `git diff --check`, physical-adapter policy: passed. Only the
  zero-occurrence `portable/templates.rs` inventory entry was added; no
  literal allowance was changed.

The first full bootstrap rerun exposed two existing tests that assert exact
missing-owned-descriptor diagnostics. The shared loader refactor restored
those diagnostics; all 202 passed on the next run. No test expectation was
relaxed.

No new laboratory database or EDT/native process was created. Public sealed
File continuation and a genuine SQL Server native/candidate comparison remain
the integrated owner's acceptance work, beyond this component's tests. The
other template codecs' Source quota migration and unsupported actual codec
gaps remain separate; do not claim unrestricted template conversion from this
TextDocument proof.
