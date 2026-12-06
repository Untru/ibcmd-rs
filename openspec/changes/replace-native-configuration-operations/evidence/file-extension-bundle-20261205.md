# Settled File extension export — historical evidence and test scope (#817)

The ordinary bundle reader contains no native executable call. All evidence
below predates this change; it is read-only, generated clean-room data.

## Independently observed exact profiles

The historical 2026-12-03 extension list/create controls examined all three
purposes on both platform builds and File/PostgreSQL/SQL Server. The previously
recorded `native-extension-create-descriptors-20261203.md` evidence validates
54/54 physical CAS addresses and 18/18 manifests, each with two complete
logical children. The File controls have active registry roots and exact
manifest storage formats, 80327 on 8.3.27.2214 and 80501 on 8.5.1.1529. The
80501 active File control had three independent local extension roots.

| Historical artifact | SHA-256 |
|---|---|
| Extension controls run index | `f2e761545b0756cc08796e53af1766df9ae5951a0afd02255366eb9a25337346` |
| Exact 8.5.1.1529 File controls manifest | `069610cae0f472b01dcad9f2a19a706c8330af4c020221475614c81254ee3b09` |
| Exact active 8.5.1.1529 synthetic File image | `be6b7623e6e806546347f9b1bd401de3ce5c92ccadda9ba7538e0326e4bb9234` |

The independently retained 8.5.1.1529 File flag/version-control manifest
`8f5f95f17129127c88d5a68f99d7addc923f6634f112f56060bc3707b268f3aa`
also records successful native `config export --extension=CoverageListPatch`
(`export-version-source`, exit 0, stdout hash
`2776a981f0670d938da7c8846e4a3b0ff033681900056ac579e9359086c63500`).
The native build hash is
`4dde71c1d061cc14c619255ec524b4ca8aca1f9bc38a92d1d766eb7d57721d20`;
the database hash before and after the read was
`95cf934e615512135b5955d525372086471bea64a2f5caa5e03b44fcfb943757`.
That control later edits the exported extension source, so it is **not** a
fresh immutable byte-parity oracle for candidate export. The exact local
active-layout evidence, not a prepared or distributed-layout assumption,
admits 80501. No unsupported storage format or 85 prepared-generation route
is admitted; prior 27 prepared selection remains separate.

## Executable regression scope

The tracked `file-infobase/extensions-8327/applied.1CD.gz` and independently
recorded `native-hashes.json` are the public bundle fixture: exact two-name
directory census, every file path and digest per child, input bytes unchanged,
existing destination preserved, and both `staged` and `mixed` inputs refused
without publication. Additional pure tests check the precise 80327/80501
dialect selection, rejection of unknown/mismatched formats, File storage
provenance, missing or corrupted referenced CAS payloads, and preservation of
the older 27-only CAS reader's profile refusal. Source File accounting and
inventory tests retain cancellation and reject next-generation registry rows.

The follow-up named-export review tightens output custody for both dialects:
the caller's lexical path, including links in existing ancestors, is checked
by the shared atomic publisher, without canonicalizing or creating the
destination during a main-configuration platform probe. An implicit dialect
is selected from the requested extension's own effective configinfo (the
27 prepared configinfo when present, otherwise its active CAS manifest)
under the same retained File descriptor. 27 prepared lookup and its measured
case/trailing-space behavior remain separate. 85 named selection validates
the complete typed registry but selects only one local extension; unrelated
distributed-use flags alone do not exclude that selected local root. Its
reachable CAS payloads are selected in bulk after the exact root, not read
from unrelated extensions. New regressions cover implicit active/prepared
27 fixture hashes, missing name without parent creation, Unix linked empty
destination/ancestor, selected local root in a registry with an unrelated
distributed-use flag, ambiguity and missing-name refusal.

The implementation was prepared in an isolated source-only worktree.
No new native, SQL, File-infobase or Cargo runs were performed, and no lab
images or raw dumps were copied. The root integration target must compile
the additive shared bundle writer, registry helper and selective File reader
together, run the tests, and verify the exact 85 frozen active read on a sealed
own executable before claiming new byte-parity or full runtime acceptance.
