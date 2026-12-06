# First attribute class in the shared S1 registry

The first attribute of an otherwise childless catalog or document previously
failed before publication because its class was absent from the service
registry. The permanent regression failed with `the registry has no class`
against the original writer, then passed with the new transition.

The writer temporarily extends class identity bindings, uses the existing
measured placement rules to insert records, and derives final class indices
from first appearance in the complete record traversal. All affected record
kind spans are remapped together. Existing names, synonyms, parents and flags
remain byte exact; an existing attribute class keeps the original path.

The first-use property was checked read-only on the public `tiny.1CD.gz` and
`default-button.1CD.gz` fixtures, the clean-room populated File migration
reference, and retained fixture/ERP registry rows. These held respectively
3/3, 4/4, 7/12, 62/1,493 and 123/187,734 classes/records, with every class used
and indices in first-use order. The retained large bases were not rebuilt
and their producer provenance was not independently reconfirmed during this
inspection. This is additional corpus evidence, not a new controlled native
first-attribute transition measurement. Private raw rows and paths are not
repository fixtures.

Verification:

- `cargo test --locked -p ibcmd-restructure-engine --lib`: 174 passed.
- The focused initial regression was observed red before the fix. Additional
  tests cover the document case, decimal-width changes of kind numbers,
  exact unrelated record tails, invalid/unused/duplicate class bindings and
  refusal of ambiguous sibling-group placement. Overlarge or missing declared
  counts return an error instead of overflowing or indexing an empty list.
- The physical policy guard passes with one new **empty** registration for
  `si/classes.rs`; all 358 previous file records are unchanged.
- `cargo clippy --locked --offline -p ibcmd-restructure-engine --all-targets --
  -D warnings` and strict OpenSpec validation pass. Integration verification
  is recorded separately on the combined head.

No backend executor or public CLI route is enabled by this change. An owner
whose child-group order cannot be established still refuses; last-class
removal and the complete lifecycle of other metadata families remain open.
The historical laboratory corpus tests inside the unit harness self-skip
when their old external snapshot folders are absent. The count above does
not claim those historical snapshots were replayed.

Independent review found that permissive UUID parsing accepted alternate spellings
as separate class identities. The follow-up uses the existing native UUID-text
grammar, rejecting simple/URN/braced aliases while accepting case-insensitive
canonical spelling. A permanent duplicate-identity regression was observed red
before the fix, then green; additional-class admission has the same grammar.
The policy baseline is unchanged by this follow-up.
