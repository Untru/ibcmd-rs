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
