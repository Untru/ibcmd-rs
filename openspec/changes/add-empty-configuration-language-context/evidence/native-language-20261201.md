# Empty configuration export on macOS, 2026-12-01

Two native builds exported a disposable file infobase created with
`--locale=en_US`. Both creation and export used `LANG=en_US.UTF-8` and
`LC_ALL=en_US.UTF-8`. The current installation's selected conf.cfg declares
`SystemLanguage=RU`. Both native executables used that setting.

| Native `--version` | SHA-256 of native executable | Native XML |
|---|---|---|
| 8.3.27.2214 | `1a35bba7883a7fdf9a8678392e4b1520df452995ce005ff225f94594e70cfe25` | 2.20 |
| 8.5.1.1522 | `d4126b8e9d96d6dce8cfd9b807981b217cd5305baacc313edab3d67939622fe1` | 2.21 |

Each fresh infobase was exported twice by native and once by the candidate
working tree on base `39eb9cc4`. Candidate debug executable SHA-256:
`244837f02397524942966a057cacade1ea0fb0a89dab48b65d80f50112bb72cc`.

```sh
export LANG=en_US.UTF-8 LC_ALL=en_US.UTF-8
ibcmd infobase create --db-path="$scratch/db" --create-database --locale=en_US --data="$scratch/create"
ibcmd infobase config export --db-path="$scratch/db" --data="$scratch/native1-data" "$scratch/native1"
ibcmd infobase config export --db-path="$scratch/db" --data="$scratch/native2-data" "$scratch/native2"
env -u IBCMD_RS_LANGUAGE IBCMD_RS_1C_CONF="$selected_conf" ibcmd-rs infobase config export \
  --db-path="$scratch/db" --platform="$platform_family" "$scratch/candidate"
```

All commands returned 0. Both native runs generated different values for
eight UUIDs in Configuration.xml (the configuration UUID and seven
`xr:ObjectId` values) and one in Languages/Русский.xml. After replacing only
these values with the ASCII bytes `UUID`, all three trees matched for each
build. This comparison checks the full path set and every other byte,
including the BOM, line endings, static class IDs, and ConfigDumpInfo.xml.

| File | Normalized SHA-256, 8.3.27.2214 | Normalized SHA-256, 8.5.1.1522 |
|---|---|---|
| ConfigDumpInfo.xml | `d9e1739e465860bb72377119299cc362ad569950994ec8c349830884551477e9` | `dfefbfc6b8b14f8844006c1797075e8745c97b48c5336d32818921de8fda2725` |
| Configuration.xml | `54ee9d624e24e19341f5a54b6436779063ccb6eb10289e1ea48b96a6635f0c99` | `ab07d5635aae2f6cbb49cc91b00da9a0c64c70dd6f5b03df18b0eefa6405194a` |
| Languages/Русский.xml | `7fc6b84bc011bf4aa78fab6222a9985f3d98bdc5d33edcbad72e268db57fbaa0` | `32b1deb5ed42f2693e4138fb83a3c0365255834623f63057944672dd4ea042ca` |

The portable controls also compare the full English tree under a conflicting
RU environment, the explicit override, and the OS fallback. A separate
native installation with SystemLanguage=EN or System is still required to
verify those paths independently on both platform families. The existing
8.5.1.1150 Linux English template remains covered by the original test.
