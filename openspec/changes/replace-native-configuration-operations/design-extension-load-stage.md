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

The numeric-shape limitation of the legacy positional root Version patch
does not apply to a completely verified CFE graph. Both independently
recorded historic 2214/1529 version witnesses import blank Version to
`1.2.3.4` (all four import/info-stage/apply/info-applied commands succeeded,
with active version still blank during staging). Witness manifests SHA-256
`80c7d3b76101791a38e85097c34bf36bad510c3859be18de5112f46598a52580` /
`8f5f95f17129127c88d5a68f99d7addc923f6634f112f56060bc3707b268f3aa`.
Only the scalar Version comparison is independent of text shape for a
complete validated/rendered candidate. When Version changes, both roots
must have a unique ordinary scalar Version property; unchanged absence is
not a change. All other properties, namespace/root
identity, child membership, structural checks and registry gates retain the
same admission. The legacy direct patch route retains its old format gate.

Coverage: parser admission/refusal, complete candidate census and packed
hash rejection, exact no-op, changed nonstructural stage, structural and
late-drift refusal. Each backend/profile needs a positive disposable-base
run and independent physical readback before marking this task complete.
