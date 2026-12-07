# Actual populated File separator inventory — #882

Exact integrated own binary `a97f7c3faf3078196eec8f776ade376b537cd73c`,
SHA-256 `2474d5caccbfb6a85de0132864dd1526363a25456b45fa8366f674664666b555`.
Each retained clean-room historical File image was bound to the immutable
manifest SHA-256
`284d0bfd2fb71b7944bbf00e4abc7c2282157e374693c647acd2e96631387a53`.
No native program was launched. For each cell, copy just the measured
applied 1CD and sealed own binary to a fresh private F scratch root, with
PATH empty and isolated settings. Run `infobase config data-separation list`
with exact `--platform` and private `--db-path`. Each returned exactly
`CovTemplate` followed by CRLF, exit 0. Both the private image and immutable
original SHA-256 remained byte-identical.

| Exact profile | Declared mode | SHA-256 of applied 1CD | Result |
| --- | --- | --- | --- |
| 8.3.27.2214 | Independent | `c1006f92962f33353cfd5ed6c133fe7aab8ce1bf279c8b4f989a3d50c4d0f37c` | PASS |
| 8.3.27.2214 | Simultaneous | `04df3395c8e59debc3a1742bedf0dc653decb726d0d383e1477436524812dd5c` | PASS |
| 8.5.1.1529 | Independent | `a90b6e71f12c516eb7013e41168eb1ce6e185977ab2b49a98d5b92c79f980525` | PASS |
| 8.5.1.1529 | Simultaneous | `d2c5f459ffad6851fb968250be2e3257f9d85db7c57c843224a62645aee7e006` | PASS |

This is a real populated File read-only regression of the shared declaration
reader, not physical data-separation application and not a populated SQL
proof. No runtime separator values, access settings, or application data
were modified or emitted. #882 remains open for populated SQL and #910 for
physical separator schema/service lifecycle.

Immediate cleanup of all four private roots verified absent, original
fixtures untouched. Temporary standalone harness (3,876 bytes) removed
and absence verified. Disk free before/after in bytes:

| Cell | Scratch (absent) | Removed bytes | C before / after | D before / after | E before / after | F before / after |
| --- | --- | ---: | --- | --- | --- | --- |
| 27 independent | `F:\ibcmd-882-read-bce089c5f323` | 137758720 | 24677810176 / 24677629952 | 33262780416 / 33262780416 | 270727495680 / 270727487488 | 251136004096 / 251129597952 |
| 27 simultaneous | `F:\ibcmd-882-read-a9d975c33206` | 137234432 | 24677629952 / 24677404672 | 33262780416 / 33262780416 | 270727487488 / 270727483392 | 251129597952 / 251128446976 |
| 85 independent | `F:\ibcmd-882-read-50c09c8f383a` | 137758720 | 24677404672 / 24677085184 | 33262780416 / 33262780416 | 270727483392 / 270727475200 | 251128446976 / 251118702592 |
| 85 simultaneous | `F:\ibcmd-882-read-5e8721243b88` | 137234432 | 24677085184 / 24646754304 | 33262780416 / 33262780416 | 270727475200 / 270727467008 | 251118702592 / 250977431552 |

Parallel local CI accounts for unrelated concurrent free-space variation.
