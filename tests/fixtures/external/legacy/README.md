# Old external-object layouts, upgraded by the platform

Each directory is the clean-room `test_processor` (`ТестОбработка`) with one
part of its container rewritten to an older layout and dumped by native
`ibcmd config export --file`. `_onecdec/make_legacy_metadata_fixtures.py`
builds them from `test_processor/input.epf` and the same 8.3.27 build (the
checked-in files come from 8.3.27.2170).

| Directory | Old layout | Native dump |
|---|---|---|
| `versions/` | `versions` names the object id and the main row separately | equals `test_processor/expected` |
| `header_v3/` | data-processor header `{3,…}`: old names tuple, no AuxiliaryForm | equals `test_processor/expected` |
| `attributes/` | own and tabular-section attributes `{10,{2,…}}` / `{2,…}`, tabular section `{2,…}` | its own `expected/`: the tabular section loses its standard attributes and the number attribute gets an undefined fill value |

The first two round-trip to the base tree byte for byte, so they carry only
`input.epf`; the test compares them with `test_processor/expected`. The third
keeps the native tree it actually produces.
