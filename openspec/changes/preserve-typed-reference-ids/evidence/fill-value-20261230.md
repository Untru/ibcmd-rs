# Catalog attribute FillValue, #1588 and #1604

Windows x64, File 8.3.27.2342, locale ru_RU. Six public synthetic inputs with sizes and SHA-256 verified against #1588 (known and unknown), its follow-up (empty, empty-missing, value-unknown) and #1604 (value-known).
Native ibcmd.exe SHA-256 `38f37715535cea530e58d5ba2e7e072c184b61b12f3e903ac290b299cf39fd38`.
ibcmd-rs 27ba76c41, debug without default features, SHA-256 `ce0c02ce6da1562a0341ef45d3e2e970cfc29684f6417393a00ff1d915e0adaa`.

Each run used separate empty data directories and disposable databases. No apply or client session.

```text
ibcmd infobase create --db-path=DB1 --data=D1 --create-database --locale=ru_RU --load=INPUT.cf
ibcmd infobase config export --db-path=DB1 --data=D2 FIRST
ibcmd infobase create --db-path=DB2 --data=D3 --create-database --locale=ru_RU --import=FIRST
ibcmd infobase config export --db-path=DB2 --data=D4 SECOND
ibcmd-rs --telemetry cf verify INPUT.cf
ibcmd-rs --telemetry cf export INPUT.cf RS --platform 8.3.27
```

All commands returned 0. Both native projections write Catalogs/Items.xml.
The controls known and empty use Catalog.Items.EmptyRef. For each of the other four inputs both native projections retain the type and value UUIDs separated by a period in xr:DesignTimeRef. The descriptor bytes match between projections for each case. This measures the XML round trip only. A raw pair is not proof of a valid reference.

The two controls also export with ibcmd-rs. The other four leave the descriptor opaque under the strict reference contract. The report names Catalog.Items.Attribute.ParentItem.FillValue, carries the original pair and distinguishes unknown_design_time_type (unknown, empty-missing, value-unknown) from unresolved_design_time_value (value-known). No XML fallback or relaxation of reference validation is part of this diagnostic fix.

## After integration with #1646

On 4ad8cfa93 (base 5e4885478), repeat the CF export above on the same six inputs.
All six Items.xml files now match the corresponding FIRST files byte for byte.
A complete inventory proves absence and permits the native UUID pair.
The reduced configuration in catalog_fill_value_reports_the_unresolved_endpoint
still exercises the opaque branch without that proof. The RS hashes below
describe the original 27ba76c41 run.

## File counts and SHA-256

Tree digest includes ConfigDumpInfo.xml and all other files. Recompute for each output directory d using Python pathlib and hashlib.

```python
def tree(d):
 h=hashlib.sha256()
 files=sorted(f for f in d.rglob('*') if f.is_file())
 for f in files:
  h.update(f.relative_to(d).as_posix().encode()+b'\0'+hashlib.sha256(f.read_bytes()).digest())
 return str(len(files))+' / '+h.hexdigest()
```

| Input | FIRST | SECOND | RS |
|---|---|---|---|
| known | 4 / 4e8c9e69c63328a4df3a15f681fcf4a7fa01575ba99c21d74b6d347332baaec4 | 4 / ddbb0083cccd7b59ebd14b19e25c38c7a0bf5f9cab58a62a7a229430f1c025e9 | 4 / 4e8c9e69c63328a4df3a15f681fcf4a7fa01575ba99c21d74b6d347332baaec4 |
| unknown | 4 / 40ba5f039305392a3fbed5cd89733d5057412a9df79c1ac932dbfa57d6cee90f | 4 / a869a73bf8110f3fc37de6dcb9c434e0d49a3adbfd74e597fb2ab7b1a94f1ef6 | 3 / 4231ba45bcb4989d79f193bb27c96932e71f633a6ea71d8dea80c0fba3df4680 |
| empty | 4 / 4e8c9e69c63328a4df3a15f681fcf4a7fa01575ba99c21d74b6d347332baaec4 | 4 / cec3225c60652bbc9a840bdd46c03d30831fb7b4b2cc166a57c0f626b13ee05d | 4 / 4e8c9e69c63328a4df3a15f681fcf4a7fa01575ba99c21d74b6d347332baaec4 |
| empty-missing | 4 / 40ba5f039305392a3fbed5cd89733d5057412a9df79c1ac932dbfa57d6cee90f | 4 / 2bb3d68f6a4983f43cee570e7808e374e71859b528dc68ef828fe77d114e1307 | 3 / 4231ba45bcb4989d79f193bb27c96932e71f633a6ea71d8dea80c0fba3df4680 |
| value-unknown | 4 / 619c10ccf22e80980da0bc35c719ddda48f60b3b48538ddd7912f6961c45d4b9 | 4 / 5d87879e57ae60c39be4df1941b52863748c7ba65a26489d68e0f7f8515d8c4f | 3 / 4231ba45bcb4989d79f193bb27c96932e71f633a6ea71d8dea80c0fba3df4680 |
| value-known | 4 / 5bbaaa8f5860e4bda15f833e28c85ac1d7ce36ed45bbf9c09576f38a187af3a6 | 4 / 7611e097ad5444b49f4299466cccead013f4e6ab7f275bdb373073c7f236395c | 3 / 4231ba45bcb4989d79f193bb27c96932e71f633a6ea71d8dea80c0fba3df4680 |
