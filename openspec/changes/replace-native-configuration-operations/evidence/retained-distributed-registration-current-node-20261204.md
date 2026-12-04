# Retained distributed registration: exact current-node-only epoch

Issue #817. This is the no-op case of a separate configuration-registration
transition, **not** an implementation of the remote-node row transition.

## Failing-first observation

The previous sealed candidate `482c486f10cb6c0d52173d82e68c20d4108ff11f`
refused the retained CommonForm composition body/flags on both File and
PostgreSQL profiles before publication: `existing application nodes require
their shared change-registration transition`. The authored stored stage and
unrelated application preimage were retained. Read-only historical and own
first-publication row censuses showed a distributed Node with only its
current node and both native configuration-registration tables present but
empty. The loaded DB was not modified by a native source tool.

## Implemented proof

Bind the exact active/effective ExchangePlan descriptors, distributed
flags and ThisNode identities, DBNames and NamesTables owner allocation,
published schema and held physical relation inventory. For each distributed
owner, only a single distinct unmarked row whose stored predefined marker
matches the descriptor is sufficient; both registration relations must be
present, defined and empty. File and PostgreSQL read their physical facts
under publication custody. SQL Server additionally emits a transaction
guard that locks and rechecks the complete node/register namespace and
the observed own-node identity, marker, count and empty register states.
The backend does not reset or synthesize registration rows in this proved
no-op scope. A remote node or any unproved, malformed/nonempty register
requires the separate row transition.

## Executed narrow acceptance

`cargo test --locked -p ibcmd-config-apply --lib distributed_leaf_ -- --nocapture`
passed **2/2**. The shared planner exercises add/inverse on both exact
profile families; absent physical proof, missing register table, wrong
current-node marker, remote node, nonempty register, and stale source
fingerprint are rejected. The real File executor starts from the small
empty File fixture, writes independently compiled generated stage rows,
performs own initial publication and retained CommonForm addition on each
profile, compares every physical non-service table definition and all its
rows (including both empty registration tables and populated Node tables),
and repeats byte-identically. It uses no platform source tools.

The physical adapter guard has the original occurrence inventory unchanged;
four new source paths each independently scanned with zero occurrences.
No native baseline is regenerated. Real CLI forward/inverse and live SQL
backend cycles are additional pending evidence, not inferred from these
tests. A distributed base with actual remote registrations remains an
open acceptance item.
