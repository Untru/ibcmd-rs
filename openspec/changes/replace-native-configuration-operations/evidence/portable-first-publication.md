# Portable first-publication plan — #817

Historical extraction evidence from the original autonomy branch. The
bounded re-integration under #866 is independently measured separately;
these earlier commands do not represent a new executor run or gate.

The planner binds all six configuration/service inputs through the physical
snapshot fingerprint. It requires a real uninitialized active configuration,
builds initial schema and service caches through the shared bootstrap engine,
and returns immutable output rows, schema and typed created tables. Storage
executors must add their physical preconditions and atomic publication.

The importer's empty `deleted` row is consumed as an input marker, rather
than promoted into Config. Nonempty or malformed first-removal lists refuse.
Staged payloads, part numbers, attributes and sizes remain unchanged; the
executor supplies a clock in its own physical timestamp representation.
Generated service rows partition at the native transport part size, with
the entire logical size retained on every part; there is no total size cap.

Validation uses the tracked native `file-infobase/tiny.1CD.gz` unchanged.
It exposed two admission mistakes in the initial bootstrap validator:
native Linux 8.5 accepts a 216/80501 no-feature version, and its versions
inventory omits the embedded root/version/versions entries. Both reader
rules were corrected with regressions; descriptor/body coverage remains
exact and all three physical service rows remain mandatory.

Commands:

```text
cargo test --locked -p ibcmd-config-apply --test first_publication
cargo test --locked -p ibcmd-config-apply --lib portable::tests::
```

Three first-publication cases and the multipart service-row test passed.
The empty-deleted-marker case was observed failing at runtime before its
fix. The tests also cover source drift, existing/reused generations,
backend clock mismatch and preservation of unrelated service preimages.
The new portable planner policy entry has no production occurrences;
all earlier baseline entries are preserved exactly.

This is a planner increment, not proof of a complete backend apply cycle.
Metadata families beyond the bootstrap engine's implemented rules and
existing-configuration transitions remain open under #817.
