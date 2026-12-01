# Empty configuration export on Windows, 2026-12-01

Two Windows installations were copied into separate scratch directories.
Only the copied `bin/conf/conf.cfg` was changed. Windows reported
`Get-UICulture` = `en-US`. For each build a fresh file infobase was created
with `--locale=en_US` and exported twice with each of
`SystemLanguage=RU`, `EN`, and `System`. Each command used a separate
`--data` directory and returned 0.

| Native `--version` | SHA-256 of native executable |
|---|---|
| 8.3.27.2214 | `11c77778927faef858fa4ab544ed627b9b6824a623ee7e5d6e6d5a0cf732d02b` |
| 8.5.1.1529 | `4dde71c1d061cc14c619255ec524b4ca8aca1f9bc38a92d1d766eb7d57721d20` |

```powershell
Set-Content -LiteralPath $conf -Value "SystemLanguage=$language" -Encoding ASCII
& $ibcmd infobase config export "--db-path=$db" "--data=$privateData" $newTree
```

The two RU native outputs selected Russian despite the English UI culture.
EN and System selected English and matched one another after masking the
generated UUIDs. The Windows-created 1CD for each build was also exported by
the standalone macOS candidate with the source of `f6df2e16`.
The candidate debug executable SHA-256 was
`5190781b7cdbb3a9d12176832980e143e6b7b1d915b37b90b7bcb409a90c6d62`.

| Candidate `IBCMD_RS_LANGUAGE` | Selected `SystemLanguage` | Candidate `LANG` and `LC_ALL` | Matching native pair |
|---|---|---|---|
| unset or empty | RU | en_US.UTF-8 | RU |
| unset or empty | EN | ru_RU.UTF-8 | EN |
| unset or empty | System | en_US.UTF-8 | System |
| en | RU | ru_RU.UTF-8 | EN |
| ru | EN | en_US.UTF-8 | RU |

For every comparison the full path set and all three files matched after
normalizing path spelling to Unicode NFC for the Windows-to-APFS transfer and
masking the same nine generated UUIDs described in the macOS evidence.
Between repeat native runs, all nine positions changed and every other byte
was stable. The normalized Russian hashes matched the macOS report for each
platform family. Both English native contexts produced the following hashes.

| File | Normalized SHA-256, 8.3.27.2214 | Normalized SHA-256, 8.5.1.1529 |
|---|---|---|
| ConfigDumpInfo.xml | `d9e1739e465860bb72377119299cc362ad569950994ec8c349830884551477e9` | `dfefbfc6b8b14f8844006c1797075e8745c97b48c5336d32818921de8fda2725` |
| Configuration.xml | `5e08c87990bc0648d72bdb50b65021e1503dd4f7f640a8c887bec49cbcc59ceb` | `093f07da129d7135c2d334d2147765242041356bfd845a9db85d27bcf037a1b6` |
| Languages/English.xml | `930241ac40b672c6cb8e5792dc8ff35fa13cdf81696e66e6b1d05b7e0dd56171` | `50e3c789b1bcec57ee2d2fac7ef6b6caa62e586d7f5156b56f2a8be91153cec3` |
