# Windows redirected query payloads, 2026-12-01

Native Windows ibcmd `8.5.1.1529` was compared with the
`x86_64-pc-windows-msvc` release binary built on `39eb9cc4` by Offline E2E,
run [46640258391](https://github.com/Untru/ibcmd-rs/actions/runs/46640258391).
The artifact ZIP verified against its SHA-256 sidecar. Inputs were disposable
copies of the public change, add, delete, rename, and owned 1CD controls from
`tests/fixtures/native-export-commands`, and the tiny ConfigDumpInfo baseline.

Each command ran in a separate child console, with independent native
`--data` and output paths. The script checked `chcp` before invoking the
program and used cmd.exe byte redirection for stdout and stderr. This avoids
the encoding conversion of Windows PowerShell stream redirection.

```bat
chcp 866 >code-page.txt
ibcmd.exe infobase config export status --db-path="DB" --data="DATA" --base="BASE" >stdout.bin 2>stderr.bin
```

The same matrix ran at CP65001 and with `info`, `--short` and `--out`.
The baseline candidate's query payloads, decoded with the correct code page
and with line endings normalized to LF, matched the native text and order.

| Payload | Native redirected stdout | Native explicit file |
|---|---|---|
| info | Selected code page, no BOM, CRCRLF | UTF-8 BOM, CRLF |
| status | Selected code page, no BOM, CRLF | UTF-8 BOM, CRLF |

For the change control:

| Payload | Native SHA-256, CP866 | Native SHA-256, CP65001 |
|---|---|---|
| info stdout | `f666bcf0964810251b5c1fd06922acc93e7807bb823d3123e65d004464fbf331` | `b6c3307cec55aad6fbc6ff46fd5131cb466a1b05b1a20392b935fd5d9b0b41e0` |
| status stdout | `0a2590629fb757522f9c2760379710c98a5e5f81be70fa121cdd839d6f1dc41f` | `926fc64fffbdc671856d7dbc2968b5a7bebf645e506204d2fd8d5ed7178b268c` |
| status file | `c77308aec54303f879445d2645daafcbc2e989c496234dfd2e3c829f079709b4` | `c77308aec54303f879445d2645daafcbc2e989c496234dfd2e3c829f079709b4` |

The baseline already matched native info's explicit XML file. Recursive
object selection matched five files. Change and addition delta trees matched
all five and seven files respectively. Native and candidate both returned
Windows status -1 for deletion, rename, an unknown object, and missing or
malformed base with an invalid status destination. Those runs do not establish
localized diagnostic byte parity. This control measured a Windows console,
and does not establish a native fallback code page for detached processes.
