# Subsequent HelpSearch master-index invalidation

Fresh native first-postimage copies of the three-document HelpSearch title
control (no application configuration) were processed on 8.3.27.2214 and
8.5.1.1529 with both complete import and selected-file import. All native
commands used isolated reference work directories. Candidate File publication
used a new copy of each saved stage, with an empty PATH and platform discovery
environment removed.

Native complete import of an unchanged source creates new Help version UUIDs;
its existing master index deletes all three stale documents, without indexing
the new versions during apply. Subsequent full help text, synonym, language
page removal, Help removal and no-op repeat leave the master files empty.
Selected-file import instead preserves the documents whose asset versions
are unchanged. Each language's document IDs retain their original positions:

| Phase | Native document IDs (en and ru, both builds) |
| --- | --- |
| Initial | 1, 2, 3 |
| Update the first Help page | 2, 3 |
| Update the second Help page | 3 |
| Update the remaining owner descriptor | empty |
| Repeat | empty |

The shared portable existing-publication plan now decodes the complete
three-stream index, resolves its declared language and document owner against
the old version map, removes stale version fingerprints, repartitions terms,
and preserves surviving document IDs and all original token positions. It
only rewrites master streams whose documents actually change. CAS per-SHA
rows are not master streams and remain untouched. The resulting Files rows
participate in the same source fingerprint, transaction, postimage and
recovery as the configuration publication. Existing Help bodies use the
complete binary-framing validator without the neutral asset quota.

Native full-import manifests 27/85 SHA-256:
`3d96540cc168bd30714e9b85a629d747598368c376dc6107fbdcb087b6beb583`,
`53b7c1b6941446e7d1eabe9bed00486700f435143491de7cf9c9a97986258c87`.
Native selected-file manifests 27/85 SHA-256:
`cdce5eaeb9c32b0b1d0a52717b31ad47035795b0e920a3b01246542f29a6218b`,
`9ea47390b689d307ec9fa56d73cf378efac7b6b8ebee89f25c4bf95bddf5939b`.
Selected-file semantic records 27/85 SHA-256:
`e1e3edb3bd2b517ff5fc14887b7d8e19319843512727f7e9942d18787313f26e`,
`73d740fc0d66a4cb8ea9e3964e7af97cdb39ca8f9f05aa4de76e25cb0e4da85b`.

On all four real own File phases (first and second selected Help change on
both profiles), six complete inflated master streams per phase were exact
(24/24), including native additional linguistic forms of surviving documents.
File recovery backup matched the frozen stage byte-for-byte; repeat reported
nothing to apply and retained the exact index. Both native input files were
hashed before and the stage rehashed after each run.

Own receipt SHA-256 for the first/second change (identical on both profiles):
`3417f7b6ea34ee636cf8136f3f3fa26557c4e6a6d160d255f651c15a2b5a6069`,
`dbd8b4b988c77390e81c4184c944ee926c95242817d271507b438799b340bd7f`.
Probe source SHA-256 `5222e6e1946e854b1ff1df35f0832ff3c0ccd05ec975acf9773943539a2238b9`,
executable SHA-256 `2e793884df3a0b0a8c8af680896a2f5fb30a92b7dd6d63c88cc9070e71bcecdc`.

The two remaining selected descriptor changes still refuse under the existing
structural admission rule. The ten full-import stage copies reproduce an
independent root footer/record-format refusal; no native fallback was used.
These phases are not accepted, and their new native references remain
available for the corresponding targeted fixes. PostgreSQL uses the shared
plan but requires its own live verification, and the existing MSSQL
exclusive/dynamic executors still need transactional HelpSearch integration.
Per-shard indexes, language-add/remove and actual help-search equivalence
remain open under task 6f.

Permanent verification:

- `cargo test --locked -p ibcmd-config-apply --test file_snapshot existing_help_index_discards_only_documents_with_stale_help_versions`:
  failed without the transition (the old document survived); passed with the
  implementation on an existing English-language CommonForm fixture, while
  a per-SHA shard and an unchanged version remained intact.
- `cargo test --locked -p ibcmd-config-apply --test file_snapshot --test first_publication`:
  26 + 3 passed, zero failed.
- `cargo test --locked -p ibcmd-restructure --lib`: 64 passed, zero failed.
- `cargo test --locked -p ibcmd-restructure-engine --test bootstrap`:
  189 passed, zero failed.
- `cargo clippy --locked -p ibcmd-config-apply -p ibcmd-restructure-engine -p ibcmd-restructure --all-targets -- -D warnings`:
  passed.
