# File CLI regression assertions — 2026-12-03

The root integration suite on `1fa875157093dde98f28ede2fa02585601dcf57f`
failed two File cases whose older assertions conflicted with subsequently
measured native behavior. Both failures were reproduced independently in an
isolated worktree at that exact commit, before changing the assertions.

| Integration case | Independent RED |
| --- | --- |
| `a_complete_high_compression_cf_module_loads_without_platform_tools` | Archive row length assumed equal to the database row (261 vs 209 in fresh run; generated version GUIDs change compressed lengths) |
| `own_file_module_change_roundtrips_on_both_profiles_without_platform_tools` | Complete raw `Params` equality before/after nonempty publication |

Neither test function exists at the checked merge base
`7aa4d29a9c4db259df1ec2a5a9436e645e258399`; the failures are not attributed
to a pre-existing merge-base defect. RED receipt SHA-256 (CF, module):
`a732aca3b8d0b51fa11cdd21da700d21bf173384bc6a6a85dbf4b9283416a72a`,
`f2d3616a866cdaefdec74b3ca9d71ecba0a6587c05e8bfabba3e603f53d9f5f9`.

## CF archive versions contract

The previously measured native 8.5.1.1529 File load of the exact tracked
synthetic `tiny.cf` (archive SHA-256
`da04d7a348e1b6e45ea703fe7363713dae4e71f9ea75322fcedd8bcec6d0b86a`)
retains all seven physical archive rows. Its five counted version pairs
expand to eight. The archived generation and every counted ordinary pair
are preserved; omitted `root` and `version` have nil identity, and the
embedded `versions` row receives a fresh identity. The existing immutable
native File receipt has SHA-256
`f9670ac389b4b663541d7fed0430e134c79ddf920d47045cd559a320bf35c1b0`
(the [archive conversion evidence](cf-native-archive-versions-20261203.md)
also records controls on both platform profiles and SQL backends).

The high-compression input modifies a known synthetic module body and its
archive version identity, not the archive's version-map schema. The amended
integration still requires the exact packed payload, size and part of every
non-versions archive row, the complete high-ratio plaintext module, exact
stage inventory and empty deletion list. It additionally checks the strict
version-map count, complete staged coverage, unchanged archive generation
and ordinary version identities, nil root/version and fresh nonnil
versions identity. The existing truncated/trailing compressed-stream
negative cases and exact live-file/prior-backup preservation remain in the
test. There is no resource-limit or production-code change.

## Independent ordinary module-only native controls

Two compact File configurations were generated from the same tracked tiny
XML used by the integration test (the 27 case uses the existing 27 empty
root/language and the same CommonModule). Both native runs were isolated
with a unique work/cache directory. For each platform:

1. Create, import and apply the tiny configuration; snapshot raw Params
   and export the configuration.
2. Edit only the module's return value from 42 to 43, import again, and
   confirm all Params stayed unchanged during import.
3. Wait for the next whole-second File timestamp; apply ordinarily
   (`--dynamic=disable`), snapshot the actual database and export again.

| Native result | 8.3.27.2214 | 8.5.1.1529 |
| --- | --- | --- |
| Export delta exclusively the one module edit | Exact | Exact |
| All 16 SI packed payloads and inflated streams | Identical | Identical |
| SI physical Creation/Modified renewed | 16/16 | 16/16 |
| Old and new SI map GUID sets disjoint | 16/16 | 16/16 |
| Raw map order and all non-version bytes | Identical | Identical |
| `siVersions` Creation preserved, Modified renewed | Yes | Yes |
| ConfigSave empty after publication | Yes | Yes |

Two opaque platform-owned `.ui` records on each native build also have
different binary payloads and Modified fields. These are not modeled by
the own executor and are not claimed byte-identical to a native publication.
The root test continues to require physical preservation of every unrelated
Params record in the own publication.

Native control aggregate SHA-256:
`5bc8337c9654beaed37e4a0d9f6719601092c3acc218ad25421416413dbbb59a`.
Per-platform receipt SHA-256 (27, 85):
`5c1de54595793e3087a80556d5e7655f933d445a5521c00851381cd2f3e24bd3`,
`b443da7495fa90b7894dc878ef822fb473770bc298647ef9ab66f1ca6a9577a8`.
These direct controls supplement the independently measured
[shared service epoch](existing-service-epoch-20261203.md).

The amended integration retains both original supported test profiles
(8.3.27.2214 and the historical 8.5.1.1150 fixture) and verifies every old/new
physical Params key, all unedited cache payloads and attributes, all 16
canonical unique nonnil new GUIDs disjoint from the prior map, exact map
wire preservation outside those GUIDs, and actual header renewal (when
necessary waits for the next whole-second tick). Every unrelated Params
row remains exact. Schema, SchemaStorage, export tree, stage emptiness,
prior backup and repeat no-op assertions are unchanged.

## Verification

Both exact filtered commands were red before the assertion correction and
green afterwards (one test each):

```text
cargo test --locked -p ibcmd-rs --test integration file_infobase::a_complete_high_compression_cf_module_loads_without_platform_tools --no-default-features -- --exact
cargo test --locked -p ibcmd-rs --test integration file_infobase::own_file_module_change_roundtrips_on_both_profiles_without_platform_tools --no-default-features -- --exact
```

The complete File-integration filter with the original pinned fixture
submodule `5c77f42be7cf67ea5dace3d57ed7fff27e42cf00` passed on the final
assertions:

```text
cargo test --locked -p ibcmd-rs --test integration file_infobase:: --no-default-features -- --test-threads=2
28 passed; 0 failed; 0 ignored; 544 filtered out
```

Final log SHA-256:
`3ee4659816b4a3eb03110847ab5a26d627f75ead500c165aa9738327eefb4531`.
The first full-filter run before initializing the pinned submodule failed
its unrelated GC-marker case at a missing fixture path; after checking out
the original pin the entire filter passed. No fixture repository content or
production code changed. The integrated full CI gate remains a separate run.
