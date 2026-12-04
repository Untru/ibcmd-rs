# Retained FunctionalOption Content and inverse visibility cache (#817)

## Failing-first regression

The generated compact two-profile fixture has a Boolean Constant, Catalog,
CommonForm with its managed body, and retained FunctionalOptions. No typical
configuration or newly generated native source is required. On integrated
base `893bfc64ea0dd3fe13d65be349278e8e868786d7`, the permanent test
`retained_functional_option_content_binds_exact_inverse_cache_and_form_removal`
first failed on Platform83 standalone adding a Content reference: `retained
FO scope was not selected, checker reasons []`. The generic descriptor
checker classifies this change as storage-structure neutral; it is not an
inverse cache publication proof.

## Typed projection

The SQL and shared held planners now select an actual retained option by
its declared source identity and schema-owned Content path, then require
the whole previous/effective closed descriptor and physical-version graph.
The raw descriptor proof changes only Content; no generic checker reason
is ignored. All declared options, not only changed ones, are verified by
complete AST recompilation and exact identity/reference resolution. The
first-publication `functional_options::content_cache` writer derives the
complete old and next inverse maps from the actual prior/published SI
registry class IDs and preorder. This reuse preserves the measured
visibility/ordering rule rather than introducing another algorithm.

The actual active `CF8B5E0F` packed cache is independently inflated and
compared byte-for-byte to the complete expected previous cache. When
unchanged (for example the invisible root is added/removed), its original
packed bytes are retained. A changed cache is published by the existing
service epoch and complete publication/preimage guards; simultaneous
CommonForm registry, HelpProps, presentation and body proof still apply.
Root membership changes also verify the full retained option graph, so an
unmodified option cannot silently retain a reference to a removed target.
New/deleted FunctionalOption identities and other descriptor fields need a
separate typed migration.

## Local verification

- Original RED above, followed by GREEN:
  `cargo test --locked -p ibcmd-config-apply --lib retained_functional_option_content_binds_exact_inverse_cache_and_form_removal --no-default-features`.
  The expanded generated test contains 12 positive transitions (6 on each
  exact profile): standalone Content reference add/remove; simultaneous
  CommonForm removal/reinsertion; invisible configuration-root addition/
  removal with byte-identical inverse cache. A second retained option shares
  visible targets, so recomputing only the changed option cannot pass.
  Every branch binds SQL projection and shared portable publication, compares
  complete inverse plaintext to the independently measured first-writer
  projection, and asserts physical schema preservation. Stale selected-row
  digest, inconsistent previously published cache, stale removed target,
  duplicate target and simultaneous PrivilegedGetMode change refuse.
- Full affected `ibcmd-config-apply` lib: 387 passed, 0 failed, 15 existing
  ignores (402 tests).
- Staged physical-adapter policy guard passed unchanged; strict OpenSpec
  validation passed.

This is the shared planning/transaction-proof checkpoint, not an assertion
that the actual six profile/backend live matrix has run. Own-only File/SQL
forward/inverse/repeat and complete physical/service census are the remaining
functional acceptance. No native source operation or platform executable
was invoked in these tests.
