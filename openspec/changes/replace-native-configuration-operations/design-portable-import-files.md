# Native selected-file staging on File and PostgreSQL

The native command imports an existing object's selected file without requiring
the descriptor or complete source tree in the input directory. A listed metadata
descriptor selects its object tree; partial mode preserves missing bodies and
skips missing listed files. Without partial, a missing listed body is removed.
An already prepared stage is the effective input for a following import, not
discarded. Selecting `Configuration.xml` is a whole-configuration import.

Reuse the existing editor source custody, shared own CF export and incremental
compiler over a verified effective CONFIG/CONFIGSAVE image. The ordinary CLI
must not inherit the editor's caller-bounded input quotas. Select paths from the
held immutable source census and the candidate's own export; verify source
identity again before publication. Never copy a source directory into a live
infobase. Resolve object ownership through the same metadata path vocabulary as
the SQL route, including owned forms/templates and root resources.

The initial integration uses the existing complete effective stage writer, as
used by the editor. Its result, including deleted names, is checked by an own
staged export against the selected expected tree. A preceding stage's physical
flag-zero deletion list must exactly agree with its version and row inventory;
read-only composition removes precisely those listed physical rows and carries
the original active inventory into the next stage. This never applies a deletion
to the database. Metadata-element flags, redundant names for absent native
optional assets, nested descriptor removal, and exact native delta-header layout
need further native measurements; do not call the entire contract complete
until then. The non-native direct selected-file API does not implicitly expand
an object or remove an absent file.

Determine the selected XML dialect from held descriptor bytes; an explicitly
configured dialect must agree. If there is no descriptor, use the validated
stored Configuration shape (V76 versus the earlier shapes) instead of silently
defaulting a modern infobase to XML 2.20.

File holds its writer lock from effective read through verified replacement;
PostgreSQL holds the same transaction/locks used by normal stage import.
Missing/invalid owners, ambiguous paths, compiler losses, inconsistent stage,
source drift or absent required files must not publish any stage. No-op
selection leaves even an existing stage byte-identical. Test two sequential
selected imports, missing partial file, descriptor-less body input, complete
object and nonpartial body removal, on both exact platform profiles and both
backends. Native copies are only the independent oracle.
