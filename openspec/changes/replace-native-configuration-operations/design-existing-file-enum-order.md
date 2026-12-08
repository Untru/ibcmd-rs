# Existing Enum value order on File (#817)

Use the [first Enum publication contract](design-first-enumeration-889.md)
to derive old and new generated rows from the retained descriptor order.
An existing Enum permutation preserves its owner and value identities,
complete retained value records, the physical relation and DBNames.
The held source and effective stage supply the descriptor census. The
admitted change consists exclusively of EnumValue order changes and the
ordinary stage bookkeeping associated with those changes.

Verify both the complete active generated relation and its physical
definition and indexes under the File write session. Publish the new
ordinal rows, the affected Registry and XDTO order and the configuration
generation in one File replacement, retaining the existing backup
contract. A mismatched descriptor, service cache, relation or row preimage
refuses before replacement. SQL storage does not consume this File plan.

Use the pinned generated Coverage Enum on both profiles. Verify source
readback, relation and cache preimages, unchanged unrelated data, a
byte-identical previous generation that can be reopened and replayed,
inverse source, stale preimage refusal and settled repeat. Owned forms,
membership changes, dynamic application, extension namespaces and mixed
structural operations are separate changes.
