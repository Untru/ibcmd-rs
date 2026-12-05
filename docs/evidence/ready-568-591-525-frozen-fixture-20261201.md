# READY3: frozen fixture scope for #568, #591 and #525

This package starts from released master
`babf7c6a0d720a6daff2d1c4721040f5acdb504c` and combines only the reverse
dependency check recommendations (#568), tool1cd/ICU research (#525), and
native role-right ordering plus its public consumer witnesses (#591).
SQL import, DCS and later vocabulary/corpus work remain separate.

The consumer deliberately pins public fixture
[`b9147cbc08fde8d7816f4dcdd7a2511f0d5a8549`](https://github.com/Untru/1c-fixtures/commit/b9147cbc08fde8d7816f4dcdd7a2511f0d5a8549)
(M), an ancestor of the public fixture PR6 history. M retains both released
`c867cbe9eff03a001968f615324a11e0986375c0` and #591 union
`209bce26f5e6409e76d99e6ea74c3d494304de89` as ancestors. Incoming work for
#776 is outside this frozen package; it is not copied from an active checkout.

M differs from209 only in corpus-index.json and six raw-help files. Its complete
coverage subtree is the same Git tree
`900a13abdf1b9c72fdec5d60122b6328ec1b6592`; all five wide profile trees retain
the same CFs, native XML, manifests, source references and recipes. The fixture
handoff records 44 passing fixture-tool tests and a completed verifier/index
run over39,848files and254native-proven sets. These are preserved fixture
measurements, not a new native run of this integrated source commit.

The existing [#591 evidence](role-rights-top-level-order-20261201.md) retains
its original source anchor `8aac99687e610b32e84250baab159f80560d5b4e`.
The following implementation/test files have exactly the same Git blob IDs
after integration with released master:

| File | Git blob |
| --- | --- |
| crates/ibcmd-dump/src/mssql_dump/role_rights.rs | 78e2d7a583ff097fcf71c7c5da9c8d681053697f |
| crates/ibcmd-dump/src/mssql_dump/role_rights/tests.rs | a46902f3b2b2a284db76aeece91ae8ba49b5bef2 |
| crates/ibcmd-schema/src/role_rights.rs | aad033fa9212328bf7fd743e3f7e6df4a515148a |

The released coverage tests are preserved alongside the added stored-right
test; their insertion conflict did not replace either block. Converter
baseline policies remain the parent-union policies from the consumer commit.
The independent aggregate full-CI result must be reported for this exact
READY3 HEAD and fixture pin before the package is treated as ready to merge.
