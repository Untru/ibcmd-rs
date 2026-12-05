# Private immutable bundle compiler context (#817)

The existing offline compiler retains process-local base rows. A parent that
has admitted a complete protected database generation compiles genuinely
changed peers in separate own processes. It need not materialize a whole main
configuration XML tree or reconstruct the reference projection from unrelated
source.

`load::reference_index_wire::encode` serializes exactly the captured
`ResolvedIndexes`: type and object lookups, all six standard-attribute facts
of each indexed catalog, constant type patterns, and compatibility mode. The
versioned compact JSON contains ordered unique pairs, not silently lossy JSON
maps. Constant patterns use the existing strict brace parser and canonical
row spelling. Canonical re-encoding must reproduce every input byte, and the
separate lowercase SHA-256 must match. This is a lookup-only projection, not
database credentials, registry rows, or permission to publish a batch.

The internal invocation is `ibcmd-rs cf load <edited> <candidate.cfe> --base
<captured-active.cfe> --platform <exact> --base-index-context <owned-context>
--base-index-sha256 <sha256>`. Both options are hidden, required as a pair and
mutually exclusive with `--base-source`. The file and parent are bound before
read, and their exact identity and bytes must still match before the worker's
verified candidate publication. The worker cannot open or mutate a database.
It keeps the complete contextual Source CFE admission and roundtrip checks.

The parent owns the context file, source and complete base preimage, invokes
the sealed worker once per changed peer, checks the returned graph and all
source paths, and remains the only publisher of the complete backend stage.
The parent `load::cfe_worker::tree_stamp` includes every ordinary file and
directory identity, including operational paths; redirects and ambiguous
names fail closed. The public worker's existing authored-tree comparison
retains its separately defined exclusions.

After the CFE worker's no-overwrite link commits, a subsequent custody or
cleanup obstruction is explicitly reported as already published, with the
bound destination and scratch paths. An unverified private candidate is
never blindly deleted by a verifier. The owning stage may remove only a
verified identity or retain an exact unbound path for diagnosis.

The tests are source-only until run on the coordinated target. The wire
projection is not evidence that the complete multi-peer import has passed
its live acceptance matrix; that evidence belongs to the backend operation.
