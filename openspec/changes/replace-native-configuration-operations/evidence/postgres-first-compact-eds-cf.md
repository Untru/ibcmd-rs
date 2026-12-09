# First compact ExternalDataSource publication on PostgreSQL

The independently measured clean-room configuration contains one language and
one ExternalDataSource with a Table, a Cube, its DimensionTable and one inline
Function. The CF inputs are the retained 9,265-byte files produced by
`ibcmd-rs` from the standalone historical controls. Their expected output is
bound to the full seven-file source inventory and 17 logical DBNames and SI
payloads.

| Exact platform | Immutable CF SHA-256 | First refusal receipt SHA-256 | Successful replay receipt SHA-256 |
| --- | --- | --- | --- |
| 8.3.27.2214 | `53def82d29892a1a13f5fa4c16970d55f5a76c4d24db97ef19df1e5e7e18dfd6` | `514e0f9064ffa425ef6985119b0f17980636799a0675b606042eaf360d8c3ef3` | `e825de8e30cbef876dcd55b0711edb72abb6b3dd2cf6de8faeb372f3346d80b9` |
| 8.5.1.1529 | `838e19b22ab2b8019005aab7be100227c57ca9d3894f55ae1df0715d17c76b5d` | `3cc2b922c9417d51c36309711d73c292914a07e2f898b61ccab2b40949b8a9cf` | `8c27e758d08f0ae45d8a712b52302acca01db89b821be07b1654f555d642cea2` |

The prior accepted tree `13fc71a01b828e6203778775ac20de4bd416def8`
loaded both stages and refused their first application before any change to
the held state. The diagnostic was “ExternalDataSource has no name for child”.

The Windows build from `c37796760a4bc351ab8a1800d33c29e8d36eccc0` had
SHA-256 `07bae840dc4422d882da712623ab97ad25065df6a8d5be109592c77bc4e41287`.
Both cases ran the public CLI with an empty PATH to create the infobase, load
the compact CF, apply it, export the configuration and repeat apply. Each
export contained seven byte-identical files. The stored DBSchema and main
SchemaStorage matched, the measured external parameter relation had the
expected columns and unique index with no rows, and all 17 complete logical
DBNames/SI payloads matched. The 946-byte EDB owner reproduced the historical
payload. The complete owner vector matched after binding its generated UUID
to the generation reported by the CLI. Repeating apply left the observed
configuration, cache, schema and catalog state exact.

The HelpProps reference entry precedes the global entry in both untouched
platform controls. Its complete 294-byte logical row has SHA-256
`2998779a9ccad7d032adcf7709397305210964307caff237140be579a0637c26`.
The publisher derives this order from the measured initial map insertion
order while preserving the full owner and global property values.

A missing Table descriptor and an unqualified target build each refused on
both profiles with no change to the held staged data, cache, schema or catalog.
The disposable test databases, tablespaces and scratch directories were removed
and checked for absence immediately. Whole-source XML compilation and full
multi-owner cohorts have separate acceptance criteria.
