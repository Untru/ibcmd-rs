# Selected File/PostgreSQL import, 2026-12-03 (#817)

The isolated selected-import implementation `f4f9209fb49acfadd30913969614a32e4f528d76`
was exercised through the actual native-free CLI on both exact supported builds.
The compact generated nonpersistent-module controls are less than 4 MiB each.
Sparse BSL without a source descriptor, a second selected owner descriptor, a
missing partial file and an outside-path refusal all preserved the expected
effective tree and unrelated data. The pending stage accumulated both edits;
own apply and repeat succeeded on File and PostgreSQL in all four cases.
The original sealed binary SHA-256 was
`764134cf50508e3a954ab6d419b4440fd0b8d25191c6db9f15c9c1112ca29077`;
the independent four-case receipt SHA-256 was
`7a918ab8e12ef58c4bc1293d52f25fc3aeb546db061ee610e7a18db92a44bdcf`.

The same sealed candidate refused a selected Help page on each backend and
profile. Its CF export index attributed the primary `Help.xml` to the stored
Help row, but reported no owning key for the emitted HTML pages/attachments.
Consequently the shared compiler discarded an otherwise valid replacement
row when only the page changed; its strict readback correctly refused the
write. RED receipts are
`449db89f724f16c1d6c5ba82b791498b051e37b7366cec514167b240bb56458a`
(File) and
`9b04b9933c140ecc8b169f6abd160c415eaeb3ae5fb6b780de7cc84d6eae35c9`
(PostgreSQL). A separate unit test reproduced the missing page and attachment
ownership in the storage report, and an actual generated Coverage class
`corpus-palette-help-and-interface` 8.5.1.1529 CF load reproduced the same
failure before the fix.

The fix `f678e833b5d6661da0ee4bc8762ee496ef8bded7` carries the exact emitted
relative paths from the Help codec into the storage report, preserving one
physical storage key for the primary XML, every existing page and attachment.
It does not infer ownership by file name, normalize away a changed page, or
weaken the compiler verification. The permanent generated Coverage CF edit
and the synthetic complete ownership test both pass. The policy guard passed
without a baseline change.

Retested with this fix and the existing retained-Help lifecycle integrated
(`18f086272ae77f6aba033fb8182c8901ea0b4e4f`, clean embedded commit; binary
SHA-256 `c64e5aeaadadb8c85efae395b74ee0e664b123e3351da7b57a6761d017187169`).
Candidate processes had an empty PATH and no platform/Java/editor overrides.
The frozen native generated HelpSearch controls were about 3.8 MB; PostgreSQL
was initialized, loaded, staged and applied by the candidate on disposable
uniquely named databases in the checked local lab cluster.

| Profile | Backend | Independent receipt SHA-256 |
|---|---|---|
| 8.3.27.2214 | File | `c9ffbbaf751c1c1703e85728e08ec5610bbf9a82c12622b719071dac9c5607d4` |
| 8.3.27.2214 | PostgreSQL | `c2dfe59b2163bd3b1c2cc84101405e6da909f03608887cfa60fb0716fff93da4` |
| 8.5.1.1529 | File | `a0ffbe72c3e9e832723cd6081a912002afaa9aec0f9cc5b424e76299e6777ae7` |
| 8.5.1.1529 | PostgreSQL | `ab76213966a87b85b2c213aeadf43cd1adcec905ed65c83231741d2c533389c3` |
| 8.3.27.2214 | File, prior native deletion | `9a6d0d8e24eae8506ea285107b91a23a52459620409c73f5bad3628c28d766fd` |
| 8.5.1.1529 | File, prior native deletion | `92c20d93cbb3c5634e157c248293a7b1127cfb588e3e90802261ee6c5bd3c597` |

All six cases passed. The four ordinary cases selected a descriptor-less
Help page, another object's descriptor, then a second Help page without an
intermediate apply. Every staged and applied tree matched the exact expected
bytes except the generated `ConfigDumpInfo.xml` version inventory. The four
applied states also matched the frozen native applied configuration's entire
logical CONFIG inventory (only the generated `versions` row differed),
DBSchema bytes and all 17 substantive SI/DBNames rows. The missing partial
file and outside path both left the exact stage unchanged. Each repeated
apply was an exact no-op. PostgreSQL additionally performed nonpartial
removal through the own selected command, accumulated another sparse Help
page edit over that deletion-bearing stage, then applied and repeated.
The two File deletion cases started from the genuine frozen native
`CONFIGSAVE` removal of a retained owner's complete Help asset and proved
the next selected edit preserved the deletion across apply and repeat.
All disposable PostgreSQL databases were verifiably dropped.

Aggregate immutable receipt SHA-256:
`9974681f887feb3536f42662a446705f210c77bcef44959c8f9e57adf4215f19`.
The external replay harness SHA-256 was
`173516a67d6501bd01d41da34fc50195871329b59ffb11217f498d2779735b3a`.
This is measured BSL/descriptor/Help selected-import coverage, not a claim
that arbitrary structural edits or every other multi-file asset family
already has native delta-row parity. No native application binaries or
private configurations are included in the repository.
