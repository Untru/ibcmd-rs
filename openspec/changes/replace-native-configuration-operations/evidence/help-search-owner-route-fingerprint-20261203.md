# HelpSearch owner-route fingerprint binding

An independent review of `4a453d11f` identified that a master document's
version was matched against every dot-suffix row with the same owner UUID,
irrespective of the actual asset role. The `default-button` CommonForm's
`.0` form body and `.1` Help body reproduce both failures:

- A stale document fingerprint equal to the unrelated `.0` version was
  retained when its true `.1` Help version was different.
- A legitimate `.1` document was refused as ambiguous when `.0` and `.1`
  shared a version UUID. The version inventory requires unique names,
  not unique values.

The permanent regression commit `19a44b278` failed both new cases as
expected. The shared planner now resolves the complete declared ownership
graph from the Configuration descriptor and the schema-owned nested
descriptor reader. The exact Help row for every supported metadata family
comes from `SourceAssetRegistry`. Configuration's document identity maps to
its contained module-group identity, as does the Configuration asset route.
Duplicate graph identities, contradictory physical Help body/version
inventory, and a retained version with changed inflated Help bytes are
refused. Unknown removed owner identities can leave stale master entries;
they are omitted. All surviving documents retain their existing IDs and
positions, and per-SHA shards remain untouched.

The corrected planner independently replays two selected-file Help changes
on each of the frozen native File platforms. Each replay reads an immutable
stage copy, runs only the own executable with empty PATH and stripped native
discovery environment, compares all six inflated native master-index
streams, checks the File backup matches the original stage and verifies
no-op repeat. The original native stage and applied reference hashes are
unchanged. All 24 streams match. Receipt hashes are byte-identical to the
preceding measured replay, on both 8.3.27.2214 and 8.5.1.1529:

| Phase | Receipt SHA-256 |
| --- | --- |
| First selected Help change | `3417f7b6ea34ee636cf8136f3f3fa26557c4e6a6d160d255f651c15a2b5a6069` |
| Second selected Help change | `dbd8b4b988c77390e81c4184c944ee926c95242817d271507b438799b340bd7f` |

The exact own-library-linked probe executable SHA-256 is
`7d9b9680c70261a2666f08cb9e75bd5f9911e4a79331e2154787c4866beef183`,
using the same read-only probe source as
`help-search-existing-publication-20261203.md`.

The complete File snapshot suite passed 30 tests following the role-binding
fix. The five focused Help cases additionally cover root
Configuration/module-group binding and refusal of changed Help bytes under
a reused fingerprint without altering the source File. A generated-source
test verifies exact routes for the nested Catalog forms and the root using
the clean-room native evidence descriptor seed. Config-apply all-target
Clippy passed with warnings denied. The physical-adapter policy guard passed
after registering the newly introduced module's empty occurrence set; its
production scanner reports zero occurrences, and no existing baseline
records or admitted literals changed.
