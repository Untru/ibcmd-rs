# First publication of DefinedType roots (#892)

Recover only the independently measured DefinedType subset of historical
`5f7e50287`, `b1f320cd8`, `0de3bdc82` and its typed-domain correction
`cabe8cdf8`. The archived evidence for `fe5b03fd3` includes complete
standalone and mixed native reference measurements on 8.3.27.2214 and
8.5.1.1529; those are historical measurements, never a runtime dependency.

Admit ordinary descriptor-only DefinedType objects with closed, supported
primitive or direct reference patterns. Prove complete stored AST equality
in the existing layout-bound immutable source graph; verify one generated
type/value pair per owner, no children or assets, non-nil globally unique
identities disjoint from reserved platform sets, and exact pattern domain.
Definitions containing another DefinedType are outside the measured native
initial-import boundary. Their already represented general type graph is
still traversed without an arbitrary depth cap, in order and with repeated
descendants, failing on actual cycles.

Generate each measured registry entry, TypeIndex slot and the actual
declared TypeSets pattern in the native collection order directly after
the global reference set. Reserve the singleton constants name once,
even for a type-only configuration; no corresponding application table
is created. Mixed physical owners use the existing allocation and registry
traversal. Attributes and tabular fields consuming an alias use the same
resolved type domain in physical schema and XDTO, without changing the
alias identity in its compiled descriptor. The independently measured
physical-use HelpProps contract (`b5953040f`, `48dfaf952`) also preserves
declared forward and reverse alias references. Each own attribute adds
member then owner; each section attribute adds member, section then owner.
Repeated enclosing occurrences and native hash-ordered global summaries
must remain intact. Other SI payloads and instance state remain on the
existing shared path.

Use small pinned public primitive and reference definitions, clean-room
Catalog/Document members, complete cache and physical-plan comparison,
actual own File create/import/apply/export/repeat on both profiles and
synthetic plans for both SQL clock types. Unknown/opaque bodies and other
families (including WSReference and SettingsStorage) are not admitted.
Live SQL acceptance and subsequent structural changes remain separate.
