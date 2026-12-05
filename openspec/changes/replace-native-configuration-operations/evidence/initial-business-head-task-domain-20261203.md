# BusinessProcess HeadTask reference domain

Four independently created clean-room File controls on 8.3.27.2214 and
8.5.1.1529 derive from the pinned public generated fixture tree. Each has
one business process bound to its actual task. The second mode additionally
declares an unrelated task, without changing the process's own target.
Native stages, applied snapshots, raw DBNames/DBSchema/16 SI, physical
readback, CF, native/reader binary hashes, generated source and manifests
were sealed in `initial-first-publication-remaining-gaps-a843c2a87c`.
Independent semantic inventory SHA-256:
`fcf85d6cabe53002164a7790f165531627312316ab17750966a8c5dd48dc919b`.

Both profiles agree: with exactly one Task metadata owner, `HeadTask` is
`{"R",0,0,"Task55",3}`, backed by a single reference column and XDTO
`TaskRef.CovTask`. With two Task metadata owners (including the unrelated
task), it is `{"E",0,0,"",0}` plus `{"R",0,0,"",4}`, a composite
storage and untyped nillable XDTO property. Therefore the domain is the
whole configuration's available task reference types, not just the task
created by the process. Existing inverse task-to-process domain semantics
remain unchanged. There is no new owner-count limit or named-object special
case. Existing missing-owner, graph and identity refusals remain in place.

The permanent test generates both singleton and unrelated-task graphs from
the public fixture tree and asserts the exact logical field type, physical
column shape and corresponding typed/composite XDTO branch. It first failed
on `45768f909` with two physical type entries where the native singleton
has one. No runtime platform subprocess, private fixture, external service
or new dependency is involved.

Verification: `cargo test --locked -p ibcmd-restructure-engine --test
bootstrap` 173/173; `cargo fmt --all --check` and the physical adapter guard
pass without baseline changes. All four independent frozen replay cases now
have byte-identical DBNames, DBSchema, XDTO, CONFIG promotion and the other
15 SI rows. The only remaining difference on this standalone branch is
HelpProps insertion order (the separate integrated cache-phase change
addresses inverse-task-before-process ordering). The eight-family mixed
control also has exact schema and XDTO after this change; cross-family
HelpProps/TypeIndex ordering is separately tracked. Exact linked helper
SHA-256 `1acb376f8a9a30b98b4b166ee9f3dea4c163d101c7a7926a53935d7b4d0ccb0a`;
the `replay-bp-final.json` receipt digests are `7c83dc4751e59588f87b9ecb737e454e82a57280612317193fbf15b1d5ee2c38`
(four BP-only controls), `1d6ea3fce76c28d871fc133c0d769a3ef2b6bda9444b67eaddca163f24aefb23`
(two cross-family mixed controls). Do not claim whole-image completion
until the integrated cache replay passes those receipts.
