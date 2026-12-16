# XML inventory comparison for #1202

The [Quality job](https://github.com/Untru/ibcmd-rs/actions/runs/49747997198/job/153261551905)
provided artifact 16976975108, `edt-missing.json` SHA-256
`618aa868fbadbcb1d9037a2c61e11d66a3ac9c709b454f081b4c5f293f031e5e`.
The rescan of 1c-fixtures `9eaf4a6ad1fc305f10e448415b59f9a3ef654deb`
matched the entire parsed JSON, including counts, missing keys and model digest.
The applicability report written to stdout has SHA-256
`1bf09e801a40d65298b40c24be25110dccf98758e77fe464a8f4e14a8dab48c8`
with LF newlines. Reproduce from the pinned fixture checkout:

```sh
python -B -m unittest discover -s tools/coverage -p test_edt_matrix.py
python -B tools/coverage/edt_matrix.py --report target/edt-missing.json
python -B tools/coverage/edt_applicability.py target/edt-missing.json
```

16 tests passed on Python 3.13. Each pair below counts properties / scalar
values separately. The last column counts investigation targets drawn from
the unknown set.

| Build and group | Observed | Needs example | Unknown | Verify |
| --- | ---: | ---: | ---: | ---: |
| 8.3.27.2214 configuration | 1154 / 638 | 0 / 0 | 787 / 1088 | 13 |
| 8.3.27.2214 extension | 401 / 169 | 26 / 17 | 1514 / 1540 | 10 |
| 8.5.1.1150 configuration | 1185 / 648 | 0 / 0 | 801 / 1111 | 13 |
| 8.5.1.1150 extension | 405 / 170 | 0 / 0 | 1581 / 1589 | 11 |

For #577 the 8.3.27.2214 extension cases include the adopted accumulation
register type `Turnovers` from `external/adopted/props_all` and the information
register dimension `Index` from the independent measurement in #1067.
For both builds, check the admissibility of `Form.Button.shape=Oval` in
context before making a positive platform fixture. Its converter test alone
cannot settle that question. This comparison exercises no SQL operation.
