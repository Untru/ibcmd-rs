# Ordered Configuration default Roles (#817)

The Configuration properties tuple stores the default Roles twice: a
first-Role UUID (nil for no defaults) and an ordered reference list. A
typed first-publication compiler must not populate one without the other.
The existing-source patch must modify both together, preserving the
unrelated properties and the old envelope's native shape.

The independent frozen initial-role controls (see the initial Role
evidence) prove this relationship on matched ordinary/default Role cases
on both selected profiles. The existing native reader independently
validates the counted design-time refs and the redundant first UUID.
The new schema vocabulary shall own the two coordinates and the exact
counted/ref envelope. Refuse malformed preimages, duplicate references,
unknown tuple shapes, non-Role references, undeclared Roles, mismatched
descriptor names and duplicate identities. No extra implementation
role-count cap: enforce only native representation and allocation limits.
Match source roles against an edited source context, not names from the
old row, so retained UUIDs continue through a rename. Empty DefaultRoles
clears the pair; an absent property does not erase a retained list.

This is **source compilation**, not active role membership or user
assignment migration. The native existing-state structural/security
transition remains subject to its separate isolated native oracle and
must not be admitted solely from this property writer.
