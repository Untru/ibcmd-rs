# Source identity-preserving metadata moves (#817)

The existing-source compiler currently builds its change set from physical
paths. A renamed top-level metadata object is therefore seen as a removed
object and an added object, even when the new descriptor carries the same
UUID. The drop set can remove the original entry and its bodies, while the
compiler's selection of entries for added files has no key for the renamed
descriptor. This is not a semantic object deletion.

Before compiling an ordinary main Configuration edit, bind a moved descriptor
to an exact UUID from the base export's descriptor-to-entry map. Require its
original descriptor path to be removed, the new descriptor to be added, the
same top-level family, and an unambiguous source name/UUID. Distinct UUIDs,
parent changes, and genuinely added and removed descriptors do not acquire
rename semantics. Do not classify a source edit as a move merely because of
similar XML, a matching name, or a same-sized body.

Transfer the base paths within the moved object's directory to the new
logical prefix. Use actual source digests from the verified base export or
the base-bound index to distinguish unchanged moved files from edited files.
Compile changed files against their original physical keys. Unchanged files
keep their complete physical counterpart, including opaque or noncanonical
packed bodies and versions. A body genuinely removed during the same edit
still leaves the physical inventory. Preserve the original root membership
rewrite trigger and the original tree diff for strict export verification
and index refresh, including checking that removed paths do not return.

This change prepares a real same-UUID existing Role stage without treating
the Role as a freshly added object or dropping its unchanged Rights body.
The invariant is common to top-level metadata families, not Role-specific.
The separate native existing-stage registry/security transition is still
required for full apply acceptance. Subordinate objects moved across owner
identities and extension lifecycle semantics have separate admission rules.

Use the permanent, clean-room Role source fixture at both supported profiles
and measure its first publication, canonical export, renamed source import,
stage and active raw rows. The test shall assert the same UUID, exact Rights
preimage, absence of deletion, and unchanged active payloads and application
data. Test the direct CF route with a verified base-bound index as well as
the normal full export route. An incorrect or ambiguous identity shall never
be published; verify the original base and previously prepared state after
refusals. No native executable is part of candidate commands. The actual
same-stage native lifecycle oracle remains tracked independently.

If the same source edit changes the role's setForNewObjects flag, an explicit
top-level right equal to the new default is still authored storage data. It
must survive in the packed Rights body. Native XML export omits unrestricted
equal-default top-level rights and then empty objects (the existing measured
export rule, not a new source normalization heuristic). The strict readback
comparison may project this behavior only for known right vocabulary and a
unique, declared and hash-bound source target, with no restrictions on that
object. The raw writer keeps the explicit values. Do not normalize the
actual export, accept missing targets, relax unrelated file comparisons or
treat the source-level change as evidence of a native security lifecycle.
