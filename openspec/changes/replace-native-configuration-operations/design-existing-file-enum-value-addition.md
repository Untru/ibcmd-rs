# Add one value to an existing File enumeration

The File permutation accepted in #959 already binds the retained enumeration
descriptor, Registry and XDTO records, DBNames/DBSchema, and the complete
generated ordinal relation. Initial enumeration publication in #889 defines
the value record and generated reference encoding. Use those contracts for
adding one ordinary scalar EnumValue to an existing ordinary Enum whose
children are values.

The existing enumeration compiler supplies the staged descriptor. The File
plan reconstructs the expected descriptor with the active owner and complete
retained values, and takes only the new record from the compiled stage. The
stage must match that description and explain the insertion and any change
of order for the retained values.
The publisher verifies the new Registry record, XDTO entry, and typed reference
and ordinal pairs, then uses the same locked File replacement and prior
generation backup as #959. DBNames, DBSchema and unrelated application rows
are preserved.

The archived [implementation](https://github.com/Untru/ibcmd-rs/commit/b2e6cc1593f8b1b8d567d052748e33d09151687a)
and [acceptance](https://github.com/Untru/ibcmd-rs/commit/91e6404a2449495a2dd99b16b6c4c936f2e8ff99)
include an authored three-to-four value fixture on 8.3.27.2214 and 8.5.1.1529.
The two Coverage Enum templates at the current fixture pin have the same
bytes as those used in the archived run. The accepted en_US File creation
path from #957 is used to build the disposable sources and databases.
Removal and typed reference migration, simultaneous changes to other
metadata and SQL publication have separate acceptance.
