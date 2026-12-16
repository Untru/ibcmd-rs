# Sparse columns in an embedded spreadsheet, 2026-12-16

Windows x64, native 8.3.27.2342, ru_RU. The synthetic input uses
coverage/8.3.27.2214/corpus-managed-forms/native from 1c-fixtures
9eaf4a6ad. Keep Configuration.xml with only its Russian language and
CovEmbeddedSpreadsheetCells in ChildObjects, the language, the common
form descriptor and Ext/Form.xml. Omit ConfigDumpInfo.xml and all CF
bodies. In Settings set columns/size to 4. Append two columnsItem
children with index 0 and 3 and column/formatIndex 2 and 3 respectively.
Append two formats containing width 72 and 120 respectively. For the
second case insert formatIndex 2 before size as the column set default.

Use separate disposable DB and DATA paths for each native run.

    ibcmd infobase create --db-path=DB --data=DATA --create-database --locale=ru_RU --import=INPUT --apply --force
    ibcmd infobase config export --db-path=DB --data=DATA XML
    ibcmd-rs cf bootstrap --base-free --platform 8.3.27 XML NEW.cf
    ibcmd-rs cf export NEW.cf RETURNED

Native export orders the width formats first (1 and 2), followed by the
text format (3). The second case has column set default 1. Both the
published v0.0.6-alpha and 2f6d587e9 refused the first native XML with
"columns has unsupported children". The writer in 9a47a690e was tested
with a local debug build (SHA-256
fa82f1273586d8cb25db97cb191869af5b93bebafbaf594ce7dac659ee72d578).
Repeat the last two commands with RETURNED as input and new output paths.
Each complete Form.xml matched native bytes twice. SHA-256 by case:

- Without default, c197f361c8183c4108866dd4cbc8e4b58a8d8646445a9bf7433b17e8d981b1c1
- With default, a12a9863e6b31f37533a031129db10fd3f9fc26b4c00caab66234abf69a11ee5

Native create with --load=NEW.cf instead of --import=INPUT, followed
by native export, also gave the second hash for the second case.
Appending an unknown mxl child to columns in either case returned 2,
retained the original diagnostic and created no CF. The private form
from #1186 was unavailable. The exact children there remain unknown.

## Complete tree measurements

A repeat on 98ad8c876 (debug binary SHA-256
476fe6260b8b0fb8420f73d7a796eda79a87c9fd4ccd50cf0ea16233b554e0a0)
compared all paths and bytes. Four of five files matched the native
export in each returned tree. Only ConfigDumpInfo.xml differed. Its
bytes are included below, so fresh exports can have different hashes.

| Column default | Tree | Files | SHA-256 |
| --- | --- | ---: | --- |
| Absent | Native | 5 | 26ea095e305a0a808177fc96cd146078c9c2ea195ebb58af9fc4c86911c27eca |
| Absent | First return | 5 | 1a8a6e68cf34c6599163c043da6b593728b8c269d7098704bb2607941841364e |
| Absent | Second return | 5 | 4635b287efba57b4b0db72cf498ab3fa66292643815c40b3d2f8a3d43132735d |
| Present | Native | 5 | db4d9fc174c1494890196e245967820ea3116d7fe7b48a6fc0176066b79f2a01 |
| Present | First return | 5 | 0ba127a5470e8b4f202200f15d2892881b44f9090a83afd808b3c36dc52d3ce7 |
| Present | Second return | 5 | 73133af0a3e7b54d111146809e7519d828103c309337dab8611085a45f10ac83 |

Save the following as tree.py and run
`python tree.py XML RETURNED RETURNED2` for each case on Windows.

```python
import sys
from pathlib import Path
from hashlib import sha256
def tree(root):
    paths=sorted(p for p in root.rglob('*') if p.is_file())
    h=sha256()
    for p in paths:
        h.update(p.relative_to(root).as_posix().encode('utf-8')+b'\0')
        h.update(sha256(p.read_bytes()).digest())
    print(root.name,len(paths),h.hexdigest())

for arg in sys.argv[1:]:
    tree(Path(arg))
```
