# Named CFE staging (#817)

`infobase config load --extension NAME FILE.cfe` is a local stage-only
operation on the existing settled registry. A complete packed CFE must have
the exact measured storage profile, a complete one-to-one logical name
census and verified packed manifest/content addresses. The selected member
must retain its captured manifest identity, including uninterpreted
descriptor bytes. Neither the command nor the stage writer creates an
extension registration, changes its activation/security state or applies
physical schema changes.

The shared complete-bundle planner receives the unchanged active content of
all other registered members. A changed candidate must export losslessly
under the captured main metadata context and pass the existing
nonstructural tree transition admission. The comparison is private and
temporary. A no-op must not allocate a new storage generation. Refuse an
unknown profile/identity, prepared stage, incomplete logical graph, invalid
source, unsupported structural change or changed source/preimage before
publication. The adapter atomically stages only ConfigCASSave, preserving
the registry, applied CAS and main content. Source custody is checked again
inside the adapter before commit. No invocation of platform executables.

Coverage: parser admission/refusal, complete candidate census and packed
hash rejection, exact no-op, changed nonstructural stage, structural and
late-drift refusal. Each backend/profile needs a positive disposable-base
run and independent physical readback before marking this task complete.
