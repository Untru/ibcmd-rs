# ParentConfigurations on full SQL Server CF load, 2026-12-16

## Scope and input

Native ibcmd 8.3.27.2342, SQL Server 17.0.1165.4, Windows integrated
authentication. The original observation was on 8.3.27.2214. Only the
Rust dry-run uses the platform-8.3.27.2214 profile. No native 2214 result
or successful Rust publication is claimed here.

Start with the public 1c-fixtures 9eaf4a6a XML tree
`coverage/8.3.27.2342/catalogs/native`. Import into an empty disposable
database. Repeat with `Ext/ParentConfigurations.bin` set to the UTF-8 BOM
and `{6,0,0,0,1,0}` (16 bytes, no suppliers). Apply and save the latter as A.
The owner is the module group in Configuration.xml, a contained object,
distinct from the configuration UUID. The root payload SHA-256 in both
archives is c71cc523fbfa272c58a0f5e60bc289df1907d03e3ba0d76f839e1fc356ff0b7a.

For an isolated control B, remove exactly the module group .4 member
and its pair in versions from A, decrement the versions count and give
the preparation a fresh generation. Preserve all remaining member payloads.
A second independent XML import can change a configuration service field
even with identical XML. Comparing the members excludes that difference.

For C, seed another database from A. In the exported Catalogs/CovTemplate.xml
replace the empty Comment with Probe1179. Import just that file and save C.
Remove the same member and versions pair from C to produce D, retaining
the fresh generation from partial import. Compare unpacked SHA-256 by name
using `cf inspect`. A to D changes only versions, the catalog descriptor
and the missing marker.

| CF | Members | SHA-256 from this run |
| --- | ---: | --- |
| A | 49 | 3abc89fd1f72e4b3c07c8db4becf77eca5acbecc67c491ca5d9f0a49d5e42f9a |
| B | 48 | 33d3bff94b67423f1b102d00c2fa7bfb7230b5cbed60a9a714ee7e0d864ff24a |
| C | 49 | 833a775b04ac70b03c0477e5ecc25ac80294a2bfa5edec431c9cadb5460e3699 |
| D | 48 | daf7fae7814a5de6ead8dc8c64c3552f1c007b18d786d7aeb196c572080b1e13 |

## Commands

Each native command used a separate --data directory. DB stands for
`--dbms=MSSQLServer --db-server=localhost --db-name=<fresh-db>`.
TLS trust on this host was per invocation on loopback only.

```text
ibcmd infobase create DB --create-database --locale=ru_RU --load=A.cf
ibcmd infobase config apply DB --force --dynamic=disable
ibcmd infobase config export DB xml
ibcmd infobase config import files DB --base-dir=xml --partial Catalogs/CovTemplate.xml
ibcmd infobase config save DB C.cf
ibcmd infobase config load DB D.cf
ibcmd-rs infobase config load DB --trust-cert D.cf
ibcmd-rs mssql-config-apply --platform-profile platform-8.3.27.2214 --server localhost --database <fresh-db> --allow-restructure s1 --dry-run
```

Use separate copies for native and Rust loads. Inspect FileName and
raw-deflated BinaryData in Config and ConfigSave, including deleted.
Export the effective configuration before and after native apply.

## Observations

Partial import retains the marker and passes the dry-run. A full replacement
without the member schedules deletion. On a clean native preparation the
list was `1,"<group>.4",1`. Replacing an already staged image also produced
`2,"<group>.4",0,"deleted",1`. Rust full staging writes
`1,"<group>.4",0`. Native apply of the Rust-prepared B removed the physical
record. Restoring A returned the marker. The observed flags do not justify
converting all .4 entries or consuming an arbitrary metadata-element flag.

The effective export of D after Rust staging agreed with native D before
and after native apply. All had Probe1179 and lacked the marker.
Tree SHA-256 below hashes the concatenation of each sorted relative UTF-8
path with forward slashes, a NUL and the raw SHA-256 digest of its bytes.
Exclude ConfigDumpInfo.xml, which carries generation identities.

| Export | Files | SHA-256 |
| --- | ---: | --- |
| With marker | 46 | fce31f9916272f6bc29cfdcfe086f354dd1559816ba4b4c3311e263743477d56 |
| Without marker | 45 | 0ec56f1fe24c22c60590da379991d46edbe87f6f50199f62a04aa6e47aac4409 |
| Catalog edit without marker | 45 | 4a3ad3fd5f54184a558f3fee0734f587e10581334cb0454a7355d83bf19b7e2b |

## Rust planner

Built with `cargo build --locked --profile iter`. The 2f6d587e9 binary
(ac785867217e991b25c4552bc560e75cbd9e7355d5bd23a01bc915a593be76e1)
refused B and D because the body owner remained. The f041993b4 binary
(5df103e8b58bc979ed0deb9f797928fc8c7c780e358c1be63cc62adb76bab247)
reported one deleted row, zero removed objects and zero blockers in both
plans. The structural check counted zero changed objects for B and one for D.
Partial save refreshed the root and version service identities while the
physical rows retained the same SHA-256.

On a separate disposable copy prepared with B, replace the raw-deflated
UTF-8 BOM deletion list, updating DataSize to the packed length, with each of the following
controls. Each dry-run exited 1 with needs_native_apply.

- Catalog UUID followed by .4 instead of the module group UUID
- Module group with unknown suffix .999
- The marker and another unexplained name
- The same marker twice

With the original isolated list, replacing the marker bytes by BOM and
`{6,0,1,0,1,0}` also refused. Restoring the original marker and list
returned the single deletion plan again.
