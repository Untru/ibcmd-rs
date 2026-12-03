# Public configuration save Source policy — #817

The failing-first File CLI test on the ordinary `infobase config save`
route refused a valid high-expansion author-authored TextDocument:
491,520 decoded bytes / 2,377 packed bytes exceeded the compatibility
200:1 ratio. The target input was successfully staged already. The native
format itself supported the body; the historical save adapter selected the
bounded codec by default. RED: `b36e17771ba1f3d1c355bf0e1436c270ba9daa0a`.

Add a checked `save_config_with_policy` entrypoint in ibcmd-dump and choose
`SourceOperationPolicy::Source` with the ordinary cancellation check in
the public main/active configuration save command. The older bounded
`save_config` wrapper remains for the explicit compatibility/research
callers. The File, PostgreSQL and MSSQL public selections share the new
entrypoint. Existing row ownership, output replacement and alias checks do
not change. Implementation: `3106416afe81d9aac1558fe63f9337cfdedb7d40`.

```text
cargo test --locked -p ibcmd-rs --test integration --no-default-features file_infobase::public_file_config_save_preserves_high_expansion_stage_and_database_rows
cargo test --locked -p ibcmd-dump --lib
cargo clippy --locked -p ibcmd-dump -- -D warnings
```

At that candidate, eight targeted integration checks passed, including the
two exact 8.3.27.2214/8.5.1.1529 File cases. Full dump library: 1359 passed,
0 failed, 1 existing ignored. Clippy and unchanged physical adapter guard
passed. The new test: stage the large TextDocument, save and compare the
complete packed row census and header/order, overwrite the same output,
apply and save the active rows, stage a second large body and compare the
ordinary main save with `--db` retaining the old applied configuration.
Source database and its backup remain byte-identical during every save,
and an output alias is refused. The ordinary CLI runs without platform
tools. No native oracle or live SQL lab command was used; live PostgreSQL
and MSSQL save acceptance remains open.
