# Legacy form bodies projected to XML 2.22 (#1619)

Windows x64, ru_RU. Production code 72f0f2330, `cargo build --locked -p ibcmd-rs --no-default-features` equivalent test binary (SHA-256 `660a50e31920ca239884acfd705202ccc4699a2d019b5fa72cdd9067048a2e9a`). Native 8.5.4.2072 ibcmd.exe SHA-256 `4f5ec44317fabf3f564baa428df6a52fb326e4c38112302334a0acb22b882c84`. No 8.5.4.2145, macOS or private ERP run.

Decode configuration.cf.b64 in 1c-fixtures e8f9acadd under coverage/8.3.27.2214 for each input. SHA-256 of decoded CF:

- combined: `05b66d881d962ccc5f4dba9eac545828e8dd6e94b519e30ba8c246460d45322a`
- corpus-managed-forms: `c1b9f0504f35f999ca61c8a8e4262eeac5c5e225eb3e9c2def0d139322d06c77`

Use new databases, data directories and outputs for each case. Read the stored configuration directly without resaving forms.

```text
ibcmd-8.3.27.2342 infobase create --db-path=DB --data=D1 --create-database --locale=ru_RU --load=INPUT.cf
ibcmd-8.5.4.2072 infobase config export --db-path=DB --data=D2 NATIVE
ibcmd-8.5.1.1529 infobase config export --db-path=DB --data=D3 CONTROL
ibcmd-rs --telemetry infobase config export --db-path=DB --platform=8.5.4 FILE
ibcmd-rs --telemetry cf export INPUT.cf CF --platform=8.5.4
```

All reported commands returned 0. The official v0.0.15-alpha release differed on every combined Form.xml in both File and CF routes. The fixed projections match native byte for byte, including XML version, property names, defaults and order. The 8.5.1.1529 and 8.5.4.2072 native sets differ only in the root XML version. The 8.3.27 control uses the pinned native tree. The scope is Form.xml only.

For the additional synthetic input start with the corpus-managed-forms native XML. Set WindowOpeningMode to LockOwnerWindow on CovButtonPictureGotoURL and CovValueTableChildDataPath, DefaultButton to true on the former's Probe button and EditMode to EnterOnInput on the latter's Value input. Import using 8.3.27.2342 create with --import instead of --load. The 2.22 projection includes LockOwner, ButtonImportance Main and AutoEditMode true. The separate extension regression checks the outer and embedded BaseForm defaults with the existing adopted/form_events fixture, without claiming native CFE parity on 2072.

## Measurement

Compute each Form.xml set digest with Python 3, passing a pathlib.Path as root.

```python
import hashlib
def measure(root):
    files = sorted(root.rglob("Form.xml"), key=lambda f: f.relative_to(root).as_posix())
    digest = hashlib.sha256()
    for f in files:
        digest.update(f.relative_to(root).as_posix().encode() + b'\0')
        digest.update(hashlib.sha256(f.read_bytes()).digest())
    return len(files), digest.hexdigest()
```

| Input / exporter | Files | SHA-256 |
|---|---:|---|
| combined release File | 934 | 5a525dae1581b8b4010aaaf7cae07e96023219677b09a4b3f44c89ede20e3d1c |
| combined release CF | 934 | 5a525dae1581b8b4010aaaf7cae07e96023219677b09a4b3f44c89ede20e3d1c |
| combined native 2.22 | 934 | c69854c3feffc2c9ca7d216b0fc4406cf7054b35fa046232389768e3f99df1df |
| combined fixed File | 934 | c69854c3feffc2c9ca7d216b0fc4406cf7054b35fa046232389768e3f99df1df |
| combined fixed CF | 934 | c69854c3feffc2c9ca7d216b0fc4406cf7054b35fa046232389768e3f99df1df |
| combined native 2.21 | 934 | 3f6355f17ffc8ccbbbf6cf99633e74fe4a6f1405a151b3cdbe74a275f7fc4c9b |
| combined fixed CF 2.21 | 934 | 3f6355f17ffc8ccbbbf6cf99633e74fe4a6f1405a151b3cdbe74a275f7fc4c9b |
| combined fixed CF 2.20 and pinned native | 934 | be070aca386f7a6df16627772abb9d314af0a342d1ccd10ebb9f5adbbceefbc4 |
| managed forms native 2.22 | 23 | 7a53bff24a965e356426150048101cea4e7e10be837fbba017a8e3f617b85ed5 |
| managed forms fixed File | 23 | 7a53bff24a965e356426150048101cea4e7e10be837fbba017a8e3f617b85ed5 |
| additional native 2.22 | 23 | 535226a16da88eebca19d9ca262433220c6a19b865115ab2e25f6907e7b9529e |
| additional fixed File | 23 | 535226a16da88eebca19d9ca262433220c6a19b865115ab2e25f6907e7b9529e |
