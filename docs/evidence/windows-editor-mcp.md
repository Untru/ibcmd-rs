# Windows editor and MCP lab (#1041)

17 December 2026, Windows x64, c811e9af83b9d13771d78ee6ef9bd135c3fdb7e2.
The small SQL and MCP checks used a debug binary from
`cargo build --locked --no-default-features -p ibcmd-rs`, SHA-256
`7c5b1d0dbd8fd802799290638b2b7b58c4239ed68bd49311c44a4afd8e0ce1eb`.

## Editor setup

VS Code 1.151.0, Node 24.18.0. In editors/vscode run `npm ci` and
`npm run bundle`. The resulting dist/extension.js has SHA-256
`e50d0d25960efd82bbc935e6d101b8323ef063660c365a863f056779afd4aaa7`.
The extension development host used a separate profile, extensions directory
and local workspace. The workspace opened in Restricted Mode. The extension
requires a trusted local folder. UI acceptance remains open.

The editor_server test binary ran 19 tests successfully with one ignored.
With its generated row fixtures and IBCMD_TEST_BINARY set, `npm test`
passed 124 of 127 tests. Three failed creating symlinks with Windows EPERM
(two export tests and a byte baseline test). No permissions were changed.

## Disposable SQL controls

SQL Server 17.0.1165.4, Windows authentication. For each profile use a new
empty database with Cyrillic_General_CI_AS. Record its database GUID before
writing and verify it again before dropping that specific database.

1. Build the public tests/fixtures/bootstrap/8.3.27.1989/xcf-2.20/minimal
   with `cf bootstrap SOURCE control.cf --platform 8.3.27`.
2. Run `infobase create --locale=ru_RU --load=control.cf --apply --force`
   and `infobase config export XML` with MSSQLServer, local server, disposable
   database name and exact platform build. The initial Config/ConfigSave
   counts were 6/0. A separate direct XML import attempt on 2342 failed
   verification on two files. No verification override was used.
3. Use the compiled VS Code RpcClient against `serve --stdio` with the
   matching [[database]] binding, agent-write enabled, Windows authentication
   and certificate trust limited to that local binding. Initialize with
   protocol 1.4 (server 1.5), list and connect. Request objects/status for
   CommonModule.Portable before and after appending a comment to Module.bsl.
   Prepare a single-file objects/import, check the exact file list, confirm
   the plan and prepare config/apply. Request exclusive apply with a private
   recovery directory, then objects/export to a new directory.

| Platform | Status after edit | Import | Apply | Returned module | Final rows |
| --- | --- | --- | --- | --- | --- |
| 8.3.27.2342 | modified | success | -32014 | not reached | 6/4 |
| 8.3.27.2214 | modified | success | success | equal | 6/0 |
| 8.5.1.1150 | modified | success | success | equal | 6/0 |

On 2342 the apply backend reported a missing mssql.config.apply capability.
On 1150 an independent native 8.5.1.1150 config export matched both selected
files byte for byte. The descriptor was 1506 bytes (SHA-256
`6723af1af0045ad29d8ed89211ed46142ceb889cb15fc0ceddea567739101fb9`)
and the module 62 bytes (SHA-256
`648a20771da0adf97fe497733171f10253c7edc925424df7a0abde9aafa7c031`).
All four small SQL databases were removed. The measurements exercise the
editor protocol separately from the interactive VS Code workflow.

## Real MCP client

Used Codex 0.159.3 app-server with an isolated home, an ephemeral thread
and a single local MCP server. The driver called Codex's
`mcpServerStatus/list` and `mcpServer/tool/call` API. Codex started
`ibcmd-rs mcp --settings SETTINGS` and acted as the MCP client. No model
turn was requested. No ERP files or ERP connection were available to this
MCP binding. The unauthenticated client's background network initialization
reported HTTP 401. The local MCP operations completed independently.

Use an unpacked copy of tests/fixtures/file-infobase/tiny.1CD.gz as
db/1Cv8.1CD and copy tiny-xml to source. Append a unique comment to the
common module in the copy. Bind database demo to db-path db, platform 8.5.1,
and [mcp] to the same database and source-root source.

- Codex listed six tools. Tree returned one root. Read returned the original
  module. Export of the common module returned its descriptor and module.
- With agent-write=false, import of this object was refused. The database
  SHA-256 remained `02e7daca5be7329e505d1dadcf5f1ea762f9dd735e926fe4ab1f8a16daaf1646`.
- With agent-write=true, import returned staged, stagePublished=true,
  restartRequired=true, applied=false. The backup had the original hash.
  The new database hash was
  `165b3fa772ce43ce27769bedb4e173ce1fef3a56919edd8cb01cf81234f6c62a`.
- After restarting the client and server, read matched the edited source
  bytes and export still returned both files. This demonstrates staging only.
## ERP preparation

ERP UH 3.3.5.1 distribution CF, 1,648,395,391 bytes, SHA-256
`ff27cf72694b66c776211b9f23d1829096432268ed6be87d4eddd32b7468dd59`.
The release build used the same Cargo command as above with `--release`,
SHA-256 `ee88e9f681c6e26fc948b0faad97b3173b0e5a4211aeacf1cee7cf2301746761`.

On 8.5.1.1150 the release binary created an empty database. Its
`infobase config load` rejected the supplied CF with
`ordinary CF contains unfinished or dynamic operation row`.
Config/ConfigSave remained 0/0. Dropped the disposable database and
verified absence. No CF rows were removed and no guard was overridden.

For the editor baseline, use another empty database and native ibcmd.exe
8.5.1.1150 with the MSSQLServer options above, separate data and temporary
directories and Windows authentication. Run `infobase create --locale=ru_RU`,
`infobase config load SOURCE.cf` and `infobase config apply --force` in order.
These are baseline preparation steps only.

Native create, load and apply returned 0 in 19.00, 820.09 and 1467.97 s
respectively. Config/ConfigSave counts were 0/0, 0/118440 and 118440/0.

## ERP tree through the extension model

Two fresh Node processes used out/rpc.js and out/configuration-tree.js
from the extension with the release server and the local SQL binding.
No other active user SQL request was visible just before either run.
After initialize, list, connect and config/pending (presenceOnly), construct
TreeModel with DatabaseSource wrapping the client's request method.
Time each awaited children call using performance.now(). Expand the root,
Configuration, Common, Catalog, Document and then CommonModule under Common.
Repeat each group immediately and count requests during the repeat.

Run 1 connected in 830.85 ms. The single Configuration root took 31.77 ms,
its 20 children 29.20 ms. Common contained 27 entries.

| Group | Children | First / repeat ms, run 1 | First / repeat ms, run 2 |
| --- | ---: | ---: | ---: |
| Catalog | 1465 | 856.86 / 0.02 | 663.94 / 0.02 |
| Document | 899 | 862.57 / 0.01 | 674.67 / 0.01 |
| CommonModule | 4777 | 853.79 / 0.03 | 246.41 / 0.02 |

Every repeat returned the same array by identity with zero RPC calls.
First means an empty tree model cache. OS and SQL caches were left intact.
These timings exclude UI rendering. The ERP editor workflow, visible change
decoration, interactive import, Apply and comparison of the returned object
against an independent native export remain unverified. No ERP edit was made.

## Independent MCP export comparison

Repeated the permitted import on another fresh copy of the same tiny fixture.
The staged database SHA-256 for this run was
`4a96c32c988fcfea0f1a98afcb387c08607f1f8f57fc86596a4905b2b3a58579`.
After restarting Codex, call export for the common module, require exactly
two entries in objects[0].files and encode each content string as UTF-8.
Compare with the bytes at the corresponding source path, keeping the BOM
and line endings. Both matched. The database hash stayed unchanged across
tree, read and export.

| Exported file | Bytes | SHA-256 |
| --- | ---: | --- |
| Descriptor XML | 1683 | `97c2b8ab9aed83af5b6c17be71c00c2d42fdeb0bb9b032262acdc13b5a875a4e` |
| Module.bsl | 186 | `50cb6c4681e2b952ade17ad8abdaac3d55d008969facacc467afbf7580151d1f` |
