# Strict CF loading of existing child-property edits

The public clean-room `native-evidence/8.3.27.2214/` seed reproduces a
pre-apply compiler defect: changing an existing catalog attribute from
String(20) to String(40) keeps every child UUID unchanged. Offline loading
therefore chose its header-only stored-row patch, retained String(20), and
correctly failed the final source-fidelity check. The permanent CLI test was
observed failing with that exact refusal before the implementation changed.

Catalog and Document selection now decodes the existing descriptor through
the portable metadata model and compares its child properties against the
source. Header-only edits retain their separate lossless patch. Changes to
types, indexes, section properties, membership or order select full object
compilation. Reference names and compatibility come from the complete source
index. An unreadable modeled preimage fails; adopted-object handling stays
on its existing route. The strict final export comparison is unchanged.

Verification: all 88 metadata-model tests and all 21 standalone `cf_load`
tests pass. The new subprocess regression runs with an empty PATH and with
the diagnostic verification override removed. It verifies the edited
descriptor, unchanged base bytes, the complete file set and all neighboring
source files except the derived ConfigDumpInfo manifest. The model test
also distinguishes header edits from nested type/index/line-number changes.

Separate removal diagnostics found an inconsistent source variation: the
attribute was removed while its form column retained the old DataPath. The
export correctly marks that unresolved reference with `~`. This is distinct
from the existing-child compiler defect; the form must be updated together
with its deleted field. An unverified diagnostic CF was exported only and
was never loaded into an infobase. It is not acceptance evidence.

This increment fixes preparation for the apply cycle. It does not establish
backend migration, native parity on every metadata family, or completion of
#817. Current combined CI remains required.

Fresh independent review approved this component after repeating all 88
model tests, 21 CF CLI tests and clippy, and reproducing the old-binary RED
and current-source GREEN. The reviewer separately approved the four new
policy occurrences for Properties/Name/Synonym/Comment routing. Only those
count-one records were added; every prior occurrence was retained.
