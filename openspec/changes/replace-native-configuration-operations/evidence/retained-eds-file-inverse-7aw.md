# Reverse one retained EDS Table field in File

The measured case removes one trailing nullable String Field from an
existing external-source Table on File 8.3.27.2214 and 8.5.1.1529. One
earlier Field remains. The owning Table, complete retained prefix,
relation allocation, and exact held source and service state bind the
File publication. This is the bounded File inverse from #821 following
the append accepted in #967.

## Replay results

| Check | 8.3.27.2214 | 8.5.1.1529 |
|---|---|---|
| Selected reverse XML compiles to the complete independent initial Table row | Pass | Pass |
| Restored Registry, XDTO and selected EDB payload agree with the independent initial bytes after inflation | Pass | Pass |
| Complete other EDB rows, unrelated active descriptor rows, DBNames and DBNamesVersion are retained | Pass | Pass |
| Other physical table definitions, typed records and verified index census are retained | Pass | Pass |
| Sparse stage, atomic apply, backup reopening and apply replay from the staged backup | Pass | Pass |
| Export restores the authored Table XML and repeating import/apply leaves image and backup byte-identical | Pass | Pass |
| Changed retained field and ambiguous profile refuse with unchanged image and backup | Pass | Pass |

The existing apply operation advances the EDS owner vector and SI epoch.
When the File contains `MobileVersions.dat`, the existing publication
prepends exactly its documented generation entry. The replay verifies
each of those transitions separately.

The read-only replay also refuses a stale prior-generation EDB row, a
retained peer descriptor referring to the removed UUID in uppercase, an
unrepresented retained row, and a noncontiguous Registry record with
the removed Field as its parent. The last control initially passed
through the contiguous leaf test. The complete parent census now refuses
it before returning a cache replacement.

The direct CLI replay runs only ibcmd-rs, using disposable copies of the
two retained 3,637,248-byte images and an empty platform PATH. The
independent initial and forward snapshot, selected source and image
hashes are pinned by the tests. The comparison proves restoration to
the independent initial state. The inverse execution is measured on
File storage using ibcmd-rs.

## Commands

Set `IBCMD_TEST_RETAINED_EDS_FIELD_ORACLES` to the retained two-profile
archive before running these commands.

```text
cargo test --locked -p ibcmd-restructure-engine --test retained_eds_field -- --ignored --nocapture
cargo test --locked -p ibcmd-rs --test integration --no-default-features file_selected_eds_field_stages_applies_and_repeats_atomically -- --ignored --nocapture
cargo test --locked -p ibcmd-metadata-model --lib table_append_preserves_the_complete_old_descriptor_and_owns_one_new_identity
```

The archive tests passed 2/2 and the generated classifier control passed.
The integration test exercised both profiles in a single process.
The SHA-256 of the tested Windows CLI is
`9dfbd8527ec558cc693e7b398b9ce6385271374d0ce789300cc4d6bec4ccc078`.
The per-profile working copies, exports and backups are disposable and
the scratch directories were verified empty after each cycle.
