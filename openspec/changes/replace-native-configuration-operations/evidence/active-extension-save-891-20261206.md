# Named active extension save — #891

Base: `68b50f949453a0f337ad5652b697fd62824420d2`. This increment recovers
the previously measured active CAS graph from the #821 history, extending
the checked readers and Source publication policy rather than admitting a
second writer or reconstructing an extension's metadata from XML.

The native-free integration RED was
`cargo test --locked -p ibcmd-rs --test integration file_extension_export::own_named_save_retains_active_cfe_graph_without_platform --no-default-features`:
the existing CLI refused the `--extension` option. On the small pinned
`extensions-8327/applied.1CD.gz` fixture the command then saved both named
extensions with and without `--db`. Reopening each CFE verified the exact
packed `configinfo` and every reachable logical packed CAS body. The
entire original 1CD was compared byte-for-byte; missing name and existing
output refusals also passed. No installed platform tool participated (`PATH`
cleared in the command subprocess).

The graph tests exercise 80327/80501 manifests, shared content addresses,
part order, flags, names, lengths, digest and missing rows. The synthetic
SQL Server model and local PostgreSQL wire fixture cover the explicit
ordinary-relation set, held row census/identity, exact registry and CAS
capture, and transactional completion/refusal prior to artifact publication.
Publication tests distinguish pre-link refusal and post-link cleanup
warning. The Source manifest test exceeds the existing stage descriptor
quota without changing stage/container write admission or bypassing
complete manifest validation.

Local results (all locked Cargo commands, with native tools absent):

| Selection (`cargo test --locked`) | Result |
|---|---:|
| `-p ibcmd-rs --test integration file_extension_export:: --no-default-features` | 16/16 |
| `-p ibcmd-rs --lib dropin::extension_save --no-default-features` | 6/6 |
| `-p ibcmd-rs --lib dropin::generation_id --no-default-features` | 5/5 |
| `-p ibcmd-rs --lib dropin::extension_query --no-default-features` | 2/2 |
| `-p ibcmd-rs --lib dropin::parse::tests::save_takes_one_file_and_db --no-default-features` | 1/1 |
| `-p ibcmd-rs --test integration dropin_cli::save_starts_in_the_platforms_words_and_stops_at_the_connection --no-default-features` | 1/1 |
| `-p ibcmd-mssql-extensions --lib` | 18/18 |
| `-p ibcmd-cf --lib` | 37/37 |
| `-p ibcmd-filedb --lib` | 41/41 |
| `-p ibcmd-dump --lib mssql_dump::cas` | 14/14 |
| `-p ibcmd-dump --lib mssql_dump::config_save` | 18/18 |

The isolated test worktree contains no full fixture checkout. Only five
public structural XML files needed by existing dump tests were copied from
the pinned `1c-fixtures` revision `e059932b527bc6e7e3f33916a30c225039076588`,
each checked against its exact Git blob before use; the initially missing
test-input failures resolved with those inputs, without source corrections.
The final strict OpenSpec and `cargo fmt --all -- --check` passed.
`cargo clippy --locked -p ibcmd-schema -p ibcmd-cf -p ibcmd-filedb
-p ibcmd-mssql-extensions -p ibcmd-dump --lib -- -D warnings` passed.

This evidence is deliberately scoped: actual File acceptance is the retained
8.3.27 fixture; both source dialects and SQL backends exercise the synthetic
protocol and graph. No fresh native comparator or live PostgreSQL/MSSQL
server was run. Real 8.5 File and live SQL acceptance remain; prepared
extension CFE selection and wider extension operations are not admitted.
Named `--report` is also an explicit refusal; normal main CF save is unchanged.

The physical adapter guard inherited one existing fingerprint in
`postgres_infobase.rs` at the exact base (`SELECT `,
`a8a9aee47a79f66a0fdafb4b63f7231b67b4fbbc304c34310d25692251a2c27d`).
Applying the unchanged scanner to every modified guarded production file
showed no new or increased fingerprint counts. No policy exception/baseline
was added. Integration must resolve the existing inherited fingerprint and
rerun the full guard.
