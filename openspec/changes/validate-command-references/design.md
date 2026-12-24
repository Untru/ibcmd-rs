# Design

Borrow the command's stored group and picture alongside owner UUID and source
position. Query the completed NameIndex by normalized UUID and check the full
top-level name shape. A child of a group is not itself a group. Resolve system
identities from the same vocabularies as projection. Only UUID sources create
object edges. Nil is allowed for the optional group.

Checking during decoding would reject forward references. Looking up targets
in XML would lose the original spelling or allow fallback to raw UUIDs.
Instead return one error holding all diagnostics ordered by source position
and schema FieldId. Only failures own diagnostic strings. The caller must
stop before publication on error. No descriptor dispatch changes here.
