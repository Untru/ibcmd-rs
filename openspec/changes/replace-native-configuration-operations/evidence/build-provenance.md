# Candidate identity without runtime tools

`build-info` reports package/version and the optional `IBCMD_BUILD_COMMIT`
and `IBCMD_BUILD_DIRTY` values captured by the compiler. Unknown values are
JSON null. Invalid supplied metadata returns an error. Runtime variables do
not override the compiled values; the command does not invoke Git, the
platform or a database. Existing version output stays unchanged.

The new CLI regression was observed red with the previous binary's
`unrecognized subcommand` result. After implementation, all 16 drop-in CLI
tests passed, including the new subprocess test with empty PATH and invalid
runtime overrides, plus the existing version/help compatibility test.

The exact release-coordinate script was also executed against a clean
committed checkout and the modified development checkout. The clean case
wrote its exact full commit and `dirty=false`; the modified case refused
before setting a clean build identity. No release or deployment was run.
The release workflow retains its existing build, audit and publish steps.
Strict OpenSpec validation and the staged whitespace check pass.

The next clean labelled candidate build must compare `build-info` with its
source receipt and retain the executable's SHA-256 before a long parity run.
This command does not establish that any configuration/backend acceptance
has completed; the full #817 cycle remains open.
