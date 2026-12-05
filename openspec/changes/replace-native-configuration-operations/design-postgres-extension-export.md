# Named native-free PostgreSQL extension export

## Missing route

`infobase config export --extension=<name>` currently resolves a PostgreSQL
target and immediately refuses, although the shared CAS decoder, XML writer,
PostgreSQL transport and protected extension registry reader already exist.
That is a real #817 capability gap. File and MSSQL source exporters cannot
implement this route by opening a different database transport.

## Design

Keep extension inventory, selected CAS graph, base-reference metadata and
source rendering separate from physical I/O. Reuse the existing strict
registry inventory/decoded envelope and CAS part framing; fetch the selected
root and reachable hashes only, never the unrelated CAS store. Read all
required relations through one held read-only repeatable-read PostgreSQL
snapshot, with locks on the fixed ordinary tables before the first data read,
complete schema/registry admission and no inherited or RLS-filtered relation.
Do not concatenate user input into SQL. A hash literal must come from the
typed fixed-width `CasHash` value. The base-index provider must come from
that same captured main generation, not a second connection or a reused
implicit-probe snapshot. Reuse the existing XML renderer and typed metadata
reference index builder rather than write a second extension converter.

The initial bounded *evidence scope* is the settled local active registry
and the complete reachable active CAS graph, on both exact observed runtime
profiles. The frozen PostgreSQL controls for the extension inventory contain
each of three extension roots, with nine checked physical CAS rows per
profile. Read them without rewriting opaque manifest/signature data. There
is no new native invocation. Ordinary larger valid graphs must not acquire
an arbitrary quota; use the existing source CAS policy, checked allocation,
strict part/digest checks and cancellation. Bind explicit source dialect to
the correct held source; if format is inferred, do not derive it from a
separately read or empty main configuration without proof. Preserve existing
File/MSSQL routes. Prepared next-generation or other not-yet-classified
states remain explicit acceptance gaps; do not treat a refusal as completion
of all valid extension export variants.

Build the new output in an owned staging directory. Publish only a complete
tree after exact graph/source validation and a successful protected read;
an occupied, linked or changed destination must not be overwritten. On any
failure close the snapshot and remove only the exact owned staging tree.
Prove missing/ambiguous name, invalid part/root/content, incompatible
relation, incomplete renderer and occupied destination refusals; no partial
published source tree or database mutation. Reuse the existing named export
report and missing-extension diagnostics.

## Acceptance

Add failing-first component and protected PostgreSQL wire tests for the real
route, including active image, observed two dialects, exact reachable graph,
one connection and DB nonmutation. Compare own exports against the exact
frozen synthetic descriptor graph using independently authored expectations
or existing typed source fixtures. Run the candidate with native executables
unavailable on small owned PostgreSQL bases on 8.3.27.2214 and 8.5.1.1529;
prove full source roundtrip where supported, complete storage snapshots and
immediate cleanup. The prepared-namespace, bundle/all-extensions and wider
native compatibility matrices stay separate until their exact lifecycle is
proven.
