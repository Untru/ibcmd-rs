# Embedded empty File layouts

File creation on 8.5.4 needs a 54-table empty schema before any data can
be imported. The application embeds these templates at build time to work
independently of the test corpus. The two files originate in
[the 8.5.4.2072 measurements by ShapaPro](https://github.com/Untru/ibcmd-rs/blob/20617e8e8d3a26eaf8822c1c70298949956936a3/openspec/changes/add-platform-854/evidence/file.md).
Both were created as empty file databases with an explicit locale. The
creator initializes instance-specific values when writing a new database.

| Template | Locale | Decompressed bytes | SHA-256 after decompression |
|---|---|---:|---|
| `ru-854-empty.1CD.gz` | ru_RU | 3989504 | `cd6387a4f22e3ad58fa19047f48cdd3d393d6213ed20189f1725d6fe8b8e126b` |
| `en-854-empty.1CD.gz` | en_US | 3989504 | `838a05015984ff9a3bb70e4246a0b4115d15ca0032b9934e1e38930f17a72cc9` |
