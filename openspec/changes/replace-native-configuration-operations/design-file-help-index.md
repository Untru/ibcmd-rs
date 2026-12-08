# Existing File HelpSearch invalidation

An admitted selected update of an existing Help body can change its version while the File master index still names the old version. Resolve each master document through the active descriptor graph and the schema-owned Help asset route. Keep only documents whose exact Help body retains its version, identity and bytes. Preserve the IDs, title and term positions of surviving documents, including any stored linguistic expansions.

Validate the complete Docs, Vocabulary and Postings streams before computing replacements. Bind all replaced Files rows to the same held File snapshot, atomic publication and backup as the staged configuration. The transition updates only affected master streams for declared languages. It preserves unchanged streams, existing streams outside that language set, and per-SHA shards.

The measured route covers an already-applied ordinary File configuration with an existing Help body and selected Help edits on 8.3.27.2214 and 8.5.1.1529. Initial index construction, new owners and language sets, linguistic analysis, query behavior, and SQL publication remain separate. Historical File receipts and protocol details are recorded in [#821](https://github.com/Untru/ibcmd-rs/pull/821).
