# Nested external sources: native-free create/prepare/apply/export

Candidate `a9422cd9610fb340dc3b728d0f0af5cc7fec286c`, iter profile, embedded
dirty=false, SHA-256 `a1c28f4f1779d4561fa682e8071b0bd41c1673bb7ae41b885a302c45aaf83bc6`.
Inputs are two immutable clean-room native File controls, on 8.3.27.2214 and
8.5.1.1529: one external source, a table and field, cube with resource and
dimension, dimension-table and field, and inline function. The frozen native
source export and data-file digest were verified before each case.

| Backend | XML (two builds) | CF (two builds) |
| --- | ---: | ---: |
| File | 2/2 | 2/2 |
| PostgreSQL | 2/2 | 2/2 |
| MSSQLServer | 2/2 | 2/2 |

All 12 disposable cases executed actual CLI `infobase create`, `config import`
or `config load`, `config apply --dynamic=disable --force`, `config export`,
repeat apply, and repeat export. CF is a candidate `config save --db` of a
verified immutable native-state copy, not injected rows. PATH was empty and
platform environment variables were removed for candidate commands. Each copy
is compact; SQL comparison here uses the native File logical service/schema
oracle (File en_US_POSIX; SQL en_US), not a claim of native same-backend
physical SQL index or collation parity.

Each case matched the complete logical DBSchema and all 17 DBNames/SI payloads,
the external-source owner payload (946 complete inflated bytes, not a partially
decoded prefix) and the vector with only the independently generated identity
different. The vector's generation matched the actual Config versions. The
native EDB packed envelope is 272 bytes; the candidate is 274 bytes. The two
complete raw-deflate streams inflate identically, SHA-256
`0ebc1633ee69116dfa5b6909961cf800e3afe45d100c8b43e7346bc02d3d2cad`.
Every one of 12 cycles also checked both CAS GC rows against their actual clock,
generation identity, a byte-identical second export and exact repeat state.

All 84 exported path occurrences were present, no extra paths. Every CF cycle
matched all seven files byte-for-byte; every fresh XML cycle matched six files,
with ConfigDumpInfo differing solely in six independently generated
`configVersion` attributes (the complete ordered XML element/attribute graph
was independently compared excluding only those 40-character values). The
CF input's logical configuration rows differed only at the new versions map;
fresh XML also retained fresh internal identities in the Configuration and
dimension-table descriptors, plus `version` on 8.5. These raw differences are
reported, not claimed byte-identical. The separate dimension-table codec proof
binds the hidden native identities before exact complete brace comparison.

Immutable run index SHA-256:

- File 4/4: `727b7f72c77d581425d6edac42c69c4e7076b0cc50e8f6fe0e2c97164e1d6dd9`.
- SQL 8/8: `63cf794b390f58604e33a000e9af6bf15a00c2f2ffb1606d122dcfb2d4c01b26`.

The indices contain per-case full input/output row fingerprints, CLI exits,
tree comparisons, repeat proofs and disposable SQL cleanup receipts. The
24 frozen planner comparisons in the [bootstrap evidence](nested-eds-bootstrap-20261203.md)
cover additional independent table/cube/dimension/primitive layouts. This
matrix proves first application of a composed nested source; changing an
existing external source and every other apply family still require their
own structural/data-preservation evidence.
