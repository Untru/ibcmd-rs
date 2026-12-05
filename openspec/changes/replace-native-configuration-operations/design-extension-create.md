# Native-free extension creation

`infobase config extension create` is a publication, not a registry-only
insert. The frozen native controls on 8.3.27.2214 and 8.5.1.1529 have
three new CAS objects per extension: root descriptor, default Role and
`configinfo`. The active digest is SHA-1 of the packed `configinfo` object;
there is no prepared CAS or restructuring state in those controls.

Implement a common typed constructor for the measured default root and
role first. The platform-specific root shape, seven contained-object
identities, default-role reference (an Extended property), hidden language
identity, purpose, interface and mobile defaults are one closed synthetic
graph. Reuse the ordinary Configuration and Role model and existing
source-independent codecs; do not copy an opaque native root or hardcode
observed application identities. Use independently generated distinct IDs.
The native footer stamp is volatile; use the already defined bare unsigned
footer in the own descriptor and normalize only the measured stamp and
the fresh IDs when comparing the complete native root. The three purposes
are measured on each platform/backend. The current controls cover empty
main configuration, ru_RU and explicit purposes. A default purpose or
explicit synonym has not yet been measured. Explicit CLI name-prefix was
accepted by the oracle but the persisted extension root slots were empty;
its general semantics remain unresolved.

The native `configinfo` carries an opaque 64-byte descriptor. The existing
own XML/CFE compiler can create an unsigned manifest with an empty
descriptor, but native acceptance of an unsigned image produced by this
new creation route is not yet proven. Do not synthesize, copy or modify
opaque signing/licensing material to obtain parity. An unsigned descriptor
plan is not permission to publish one. Likewise the shared registry
metadata identity, File/MSSQL epoch and physical generation must be
established by exact controls before any mutation. Native creation may
initialize ancillary Params/locale or DB-copy state; retain the project's
explicit ownership boundary for licensing `.ui` records, never create or
alter those, and do not silently omit other required side effects.

The next pure checkpoint binds the generated root and Role bytes to a
closed unsigned `configinfo` and three distinct packed SHA-1 addresses.
The graph must reopen under its own (not database) provenance, with the
exact two expected logical descriptors, empty manifest descriptor, and no
unaddressed objects. The existing own exporter must be able to read that
graph on both profiles for all three explicit purposes. This authoring and
readback evidence alone does not establish native activation, initial
registry/epoch allocation or ancillary service mutations; no publication
route is admitted by this checkpoint.

An eventual publication must atomically bind the generated complete CAS
graph, registry identity/order, generation and existing target preimage in
one File replacement or SQL transaction, read back the result and preserve
all unrelated state. Reject unsupported profile, ambiguous names, dirty
stage/NGS/restructuring, distributed or authentication/remote modes and
unclassified physical state before any mutation. Build and verify the
independent typed descriptor plan now; keep the `create` command refused
until native acceptance and complete storage mutation proofs exist.
