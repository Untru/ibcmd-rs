# MSSQL retained Catalog text template body omission

An own archived executable at `6a180047465f4ef2cfa6854b5aa75520618dbb99`
seeded a small retained Catalog TextDocument in each disposable SQL Server
database. The current executable at `5020fb4ef7f804d07069d2072a52569fbb984eb5`
exported the same tree on both platforms. After omitting only the
`Templates/OwnResourceTemplate/Ext/Template.txt` source, the full import
refused because its candidate state would still export the omitted file.

| Platform | Binary SHA256 | RED receipt SHA256 |
| --- | --- | --- |
| 8.3.27.2214 | `4c794144e9a04b3bea9448a3b8b5862baeda28b82a795e01afc6ed7f59e665ea` | `ddd40736ef028334d7facf1967df6287bccf5bc1474ffbc7ca586b0c5390517d` |
| 8.5.1.1529 | `d80433d431108f1c7284d23eff428b844ac770bc452e0a5ee88f2b38363e3fde` | `2f74d5cb2c7360a8d2ff9e13bb69847b1dc3abd62d396460872929ab3307047` |

Both runs verified the unchanged database after refusal. The SQL databases,
their backing files and each per-run scratch tree were removed and checked
for absence.

## Own import and apply

The locked Windows CLI from `258be4bea424f4ad1e655707accd5aee7f38c50f`
(tree `77354e4a6bf4dc2a30b41ac6ba91828e52f207ea`, binary SHA256
`26694eaf1fd1bbc30b3d673835ddbbd04613426ea32c56a07b1fd1d4bf29793f`)
passed both profiles with an empty CLI search path. The same synthetic
Catalog was seeded using the archived own CLI. Each database held two
Catalog records and one owned text template before the omission.

| Platform | GREEN receipt SHA256 | Recovery payload SHA256 |
| --- | --- | --- |
| 8.3.27.2214 | `df85ef30fc44fd906a58ffb1071409a4fcbc00e5e75ddd3f9b4ffb9e813d08a1` | `f61a1cc8609221a8714485d3961ece0e3af912f559db53964ca498576a1b4573` |
| 8.5.1.1529 | `71c4e10a9f7c5ba419e564aaa1c029fb4f214e048c76075c6aab3d26f0766a12` | `b79e55b5181420077c19192571ac86d1aea9b0bc1bc2d19670309bb39d922b4c` |

The import removed one body entry from the versions map. It renewed the
configuration generation and the three standard service stamps, preserving
the root and version payload bytes and the remaining object stamps.
Mixed omission with another asset and publication without recovery bytes
were refused. An actual rehearsal rolled back and preserved the complete
active and staged row checksums, the application records and the schema.
Public apply committed the removal. Its recovery payload contained the exact
previous stored body. The exported files matched the body-free input
byte for byte apart from generated export inventory. A repeat apply was a
no-op with matching staged and active checksums. Each test database,
its data and log files, and its per-run scratch were removed and verified
absent.

Both exact source-side Rust tests passed, covering descriptor identity and
the durable removal inventory. The physical-adapter policy guard and strict
OpenSpec validation passed.
