# Initial publication of historical managed forms

Three minimized storage families have native retention recipes in the pinned
1c-fixtures submodule. See `coverage/<platform>/<set>/input/recipe.json` for
the reference procedure, source profile and body hashes. Both target XML
dialects use the same stored forms. The original writer builds are unknown.

| Set | Container / root | Measured control |
| --- | --- | --- |
| corpus-legacy-html-layout37 | 2 / 37 | HTML field 32, unnamed string pattern |
| corpus-legacy-dynamic-table42 | 3 / 42 | Dynamic list table 49, nil command placeholder |
| corpus-legacy-object-bindings46 | 3 / 46 | Input and label fields 33, standard object paths |

The validation view checks a counted root, one attribute, bound controls,
the revision 19 command bar with its implicit button and the revision 21
navigator when present. It checks the exact historical trailer before
expanding default values. It retains the navigator in the validation view.
The existing type resolver checks the standard field against the declared
owner. The descriptor index gives the local generated type name, while
XML uses a qualified name. The validator qualifies only local names before
the shared owner lookup. Only the original bytes reach the publication plan.

## Reproduction

```text
cargo test --locked -p ibcmd-restructure-engine --test retained_forms
cargo test --locked -p ibcmd-rs --no-default-features --test coverage_round_trip coverage_stored_forms::
```

On the parent change, direct CF application rejects the HTML container and
the table root. The first suite checks the four original bodies on both
platforms, renamed controls and malformed records. The second creates fresh
file databases and compares every active configuration payload with staging
and every exported file with the pinned reference, including the previous
eight common-form sets. The catalog cases also require the owned-form
planner for end-to-end publication. Unsupported storage remains an error.
