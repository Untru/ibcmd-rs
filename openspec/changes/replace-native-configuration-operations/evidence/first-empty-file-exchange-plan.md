# First File publication of an empty ExchangePlan

The control projects one Language and one ExchangePlan from each archived
`one-empty` source. It preserves the original plan, generated types and
ThisNode identities. The full archived configuration also declares styles.
The untouched archive first failed before publication on an unsupported
Style, so the projection isolates the ExchangePlan transition. The staged and
published native controls were read from frozen copies.

| File release | Locale | Create and import | Apply, export and repeat | Native Node and index readback |
| --- | --- | --- | --- | --- |
| 8.3.27.2214 | ru_RU | Pass | Pass | One row, nine columns, four valid indexes |
| 8.5.1.1529 | en_US | Pass | Pass | One row, nine columns, four valid indexes |

The baseline CLI at `c4247fbeeaedeee08dbe67f56b97723790ee30c1` created the
projected bases and imported the source. Both apply calls refused on the
unimplemented ExchangePlan path. The complete staged file and its prior
backup stayed byte-identical.

The Windows CLI at `b82641af3669913186d3141ab87f508694099c4c` was built
with `cargo build --locked --no-default-features -p ibcmd-rs --bin ibcmd-rs`
using the repository's pinned Rust 1.95 toolchain. Its SHA-256 was
`bf551d7c14c0d7aac97d555f2723612d9ed86a02583aaf88cff519fd384a4bff`.
Both calls ran with an empty PATH and used this binary for create, XML
import, apply, XML export and repeat. The backup equaled the full pre-apply
stage. The repeat preserved the database and backup byte for byte. The
roundtrip XML preserved the ExchangePlan UUID and declared ThisNode.

The opt-in `file_snapshot` tests generated the stage with the own CLI and
verified the complete Node definition against each archived applied image.
The row's seven stable cells, including the File rowversion and ThisNode
storage bytes, matched the archive. The physical reference and clock came
from the new publication. Both raw native and freshly published index
trees matched the measured key encoding. The empty text index component is
`01 00`, as observed in archive commit `d16e38ed5`, before the next key
component. The tests also verified the Node number, names and table cache,
owner registry record, generated types, HelpProps, XDTO definition and empty
registration content cache. Applying without an exact target build refused
before touching the stage or creating a backup. The normal `file_snapshot`
suite passed all 29 tests, alongside the two opt-in archive comparisons.

The run removed both disposable bases, backups and source trees after each
trial. The File proof covers this first forward publication. Change
registration, distributed plans, SQL execution and first-publication
recovery have separate acceptance criteria.
