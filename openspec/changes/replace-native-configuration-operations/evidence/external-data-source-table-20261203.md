# External data source Table descriptor — measured source inverse (#817)

Both exact builds `8.3.27.2214` and `8.5.1.1529` accepted the same
standalone generated external-source metadata. No external data connection was
configured or opened. The laboratory controls use the generated Coverage
standalone configuration, a fresh synthetic name/identity for each child,
and the already tracked EDS matrix's measured Designer property shapes.
The completed compact File bases are 3.4 MiB; staged bases are 3.3 MiB.

The original sealed native-free candidate `6d4d7fec4` refused all four
root/child descriptor inputs before publication. The compact native runs
produce root, Table, Cube, DimensionTable and an inline Function; the two
native receipts have SHA-256 values
`7274f34706e986fb8d5fc957b7499479882d82e64a3e7b81b6ff9b97202b9efd`
and `dcc5c0391f5eba9d27ff9dacf45653fd0b1f40afdc172be8591c83185fff3e3b`.

Test-first `92833a28c` reproduces the measured `Table` compilation failure
against the existing public fixture on both XML dialects. `8ff895196`
compiles that exact descriptor and two further measured cases. The table
expression stores **two** identical strings in the native expression bag;
the object-data variant binds the actual Field identity in both differently
typed reference lists and the bare presentation reference. Inputs with an
unowned field, an unknown property or an incorrectly bound namespace refuse.

| Native XML/source variant | 27 byte equality | 85 byte equality | Decoded bytes |
|---|---:|---:|---:|
| expression (nonempty) | exact | exact | 1750 |
| object data / KeyFields / InputByString / presentation / DataLockFields | exact | exact | 1948 |

The fresh direct native create/import/apply/export receipts have SHA-256
`e6d4a1bd84b3b452b0b9247c64784dfe5539ed1bdc5b88f8e4c817645f97b3f4`
and `b6144f9fc59770d3bcb9fa72f9bbb4d2836c82be49f90217d0699d5c44312086`.
Native inflated Table record hashes respectively:
`c08f5a8f405acb613f1bbdd118e74ea1b793b91fa8b336e53e8a34ec05e161f5`
and `13dee03124df8f5c9e80750c3db2dbe0fdb8072f5415fc3da82b8819c82094c3`,
equal across both profiles. The standalone candidate replay linked the
actual metadata-model crate and compared full inflated wire bytes against
all four frozen native rows, not only its own exports. Probe SHA-256:
`4711b2e5a48c5cbdc6f1255209c5e879be1814247aa31fb8757206020e77b680`.

Verification: full metadata-model library 98 tests, focused child suite
11 tests, all-target Clippy `-D warnings` and physical-adapter policy guard.
The new guarded source file contains zero occurrences; the existing baseline
was preserved with only that empty inventory entry added.

This proves the measured Table descriptor source inverse only. Cube and
DimensionTable compilation (including their native-generated hidden IDs),
owned command variants, the complete nested EDS graph and live first/existing
publication on all three backends remain open; no partial result completes
#817 or the new OpenSpec requirement.
