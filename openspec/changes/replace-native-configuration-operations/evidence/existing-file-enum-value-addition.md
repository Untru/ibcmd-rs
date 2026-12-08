# One new EnumValue in an existing File enumeration

This case uses the same public enum descriptor blobs as the
[historical insertion](https://github.com/Untru/ibcmd-rs/commit/91e6404a2449495a2dd99b16b6c4c936f2e8ff99)
and extends the existing File permutation regression from #959. The fixture
pin remains `a9209ae5d14e4cc687028b43e308e9672316fed2`.

```text
cargo test --locked -p ibcmd-rs --test integration --no-default-features file_infobase::own_file_existing_enum_value_order_roundtrip
```

At failing-first commit `5ead0b1def98cd834db7fc2180bdb50975f98774` on
master `3ce1f68cf3ab1cd3cf12329777c399a8e5e7b227`, XML import staged the
new value. File apply rejected the combined `EnumValueAddedOrDropped`
with `Added` and `EnumValuesReordered` reasons on 8.3.27.2214. Log SHA-256
`d30400c1e5d743bfdd6ec840ac4328a07c9f2974861223df7b99252946cf4bba`.

At implementation commit `d20055a3262b842a109ad93a55caa3635a6aa432`,
the public File commands completed the case on 8.3.27.2214 and 8.5.1.1529
without platform tools on PATH. The test compared the complete canonical
source and ConfigDumpInfo identity census, all generated reference and
ordinal rows, generated indexes, Registry and XDTO changes, and unchanged
DBNames and unrelated relations. It checked refusal on a stale generated
preimage and a later removal, reopening and applying the exact staged backup,
and byte-identical settled repeat. All disposable databases and scratch
directories were removed and verified absent. Log SHA-256
`a03257c4a5120f2e9d1b52a1a802b10aaf0d755c36ff5c719a7cd89db8912a1e`.
