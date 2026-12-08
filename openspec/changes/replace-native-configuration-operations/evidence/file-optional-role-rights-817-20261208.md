# Optional Rights body of a retained File Role (#817)

## Scope

The ordinary File path adds or removes one Rights body of an existing declared Role. The complete version and row census binds the selected body to the unchanged Role. A removal carries one physical deletion marker. The locked writer retains the ordered security relations, existing users and unrelated application data.

## Failing-first and local gates

The exact test-only commit `d5a3495599c30d0ea461e0173c91bcc22f1a549f`
failed `existing_file_role_toggles_optional_rights_body` with
`object/asset membership requires a typed lifecycle transition`. Test log
SHA-256 `4C4BB9DD822EB2F8FAAAEF0DDAD591375C5EC67392680696E52E36D2FADA52DB`.
The generated File fixture was removed and verified absent.

The exact implementation tree `64e00986c6e6a2dd1f836a747b0551f78e2c5d52`
passed all 29 tests in `cargo test --locked -p ibcmd-config-apply --test file_snapshot`.
The suite covers exact remove and restore, wrong or duplicate removal markers,
missing security census, stable body edits, Help invalidation and ordinary copy.
The scoped test log SHA-256 is `A0C5E051680941A48B4ACB06B44CD3A5814CBA7F17A8109F9CF4E381CF8801E8`.
Strict OpenSpec 1.6.0 and the physical-adapter policy passed.
`cargo clippy --locked -p ibcmd-config-apply --all-targets -- -D warnings`
passed at the same tree. Its log SHA-256 is
`89057EAA9513F3277EF1EA8AAD47B80A84E3AFC2B88B76FB994E4394D24FC4DF`.

## Exact live File application

Clean source `b18fe2a2ed3dc1b6f7abecf0a716fa5f88bdeecd` on master
`55d635cf5a119a824a9a45be1232fd44fcdf9d91` produced the executable
SHA-256 `8CD6E9E82036E609837F0743959B8BF7827AB1F88C8FEFA86E75B8E6671666F2`.
The compact readback matrix SHA-256 is
`412D7439226EAF9D8D222E483DA04B5673EC5B55FAF421B678B2EF6627036CF0`.

| Exact 1C runtime | Present → absent → present | Absent → present → absent |
| --- | --- | --- |
| 8.3.27.2214 | PASS | PASS |
| 8.5.1.1529 | PASS | PASS |

All eight published directions used ibcmd-rs to import, apply and export.
The independent Enterprise runtime provisioned disposable synthetic users,
then observed effective Catalog Read and View through ordinary authentication.
The retained access Role allowed the synthetic viewer to sign in through both
permission states. Each direction checked the staged recovery copy, exact
canonical source, the sole Rights identity membership change (11 ↔ 12),
unchanged unrelated metadata versions, and an identical image after repeated
empty-stage apply. The independent counts-only comparer verified the four
security relations and three user rows, 67 application relations, six
application rows and 25 index entries. All four disposable File copies and
source trees were removed and verified absent (73,357,852 logical bytes).
The frozen inputs retained their original digests.

Each run used one disposable case at a time. The final temporary build scope
was removed and its absence verified after the scoped checks.
