# Design

## Decisions

1. Run `agent --stdio --settings FILE --database ID --source-root DIR --export-root DIR [--recovery-root DIR]`. The launcher is the trusted OS operator; stdin/stdout is the only transport. An external authenticated SSH session may launch exactly this command; there is no listening socket, shell dispatcher, authentication service or public API. The agent is not a filesystem sandbox for an untrusted OS peer.
2. Use `server::serve`'s framing, worker, cancellation and shutdown, with a distinct policy at the worker boundary. Only documented agent request fields are accepted. `initialize` cannot load caller-provided settings or add infobases; fixed targets and folders are injected into the existing typed methods. The editor mode and MCP remain unchanged.
3. Load one explicit settings file once, require exactly one matching non-mask entry and an explicit SQL server if using MSSQL. Authentication comes from the operator's existing settings/environment, never from request fields. A write requires `agent-write = true` on the selected entry and `confirm: true`. `verify` is always true. Offline rows are never writable; file apply is not exposed through vendor tooling.
4. Roots must be existing absolute directories, canonical and pairwise disjoint. Reject symlinks, hard links, junctions and other non-regular entries in touched trees. The operator must own/control the trees and prevent concurrent untrusted modifications during execution. Commands never accept arbitrary host paths; export writes only within the configured export root, apply recovery only within the recovery root. Export plans reserve an independent staging directory within that root; failure removes it, success returns the directory for caller-controlled consumption and cleanup.
5. Reuse `StoredConfiguration`'s version-based invalidation and bounded caches. After attempted import/apply, discard cached sessions and pending plans even when the operation fails; a subsequent request reopens the fixed infobase. The existing SQL staging worker is intentionally not folded into the long-lived process: its process-wide compiler caches are target-sensitive. No new dependencies or storage writes outside admitted existing routes.

## Alternatives

- A copy of the native SSH agent would add an authentication and network service; external SSH is sufficient for authorized operator automation and keeps transport policy outside this binary.
- A generic command-line runner would expose arbitrary paths and modes and would not reuse the engine session. Use the narrower typed operations instead.
- Reusing the editor's client-controlled initialize/credentials directly would not pin the operator's profile. Keep the old editor interface intact and restrict only the agent surface.

## Risks and scope

The agent does not create unsupported write profiles or implement new activation paths. SQL staging starts its existing fresh worker. External modifications to on-disk roots or infobases are subject to existing engine checks; operators must serialize writers and keep the required recovery data. The same authenticated OS principal can already run the CLI; this protocol is not intended for delegated access by untrusted clients.
