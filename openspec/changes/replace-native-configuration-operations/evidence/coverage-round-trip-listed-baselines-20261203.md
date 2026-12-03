# Independent measurement of listed Coverage families (2026-12-03)

The mandatory Windows offline matrix on checkpoint `9919849d9` reported nine
8.5.1.1529 per-family baseline sets as unmeasured. That was not a new refusal:
the combined configuration now compiled, so the former fallback selection no
longer tested its constituent sets even though their baseline entries remained.

The fallback scheduler now retains the existing successful-combined shortcut
only for unlisted class sets. Every class set referenced by a listed baseline
entry is run on its own until its actual resolved outcome is established. The
gate still refuses unexplained differences, changed refusal reasons and missing
measurements. No baseline file was changed for this scheduler correction.

With fixture pin `5c77f42be7cf67ea5dace3d57ed7fff27e42cf00`, run:

```text
cargo test --locked -p ibcmd-rs --test coverage_round_trip --no-default-features -- --nocapture
```

Set `IBCMD_ROUND_TRIP_REPORT` to a new report path. The first complete
remeasurement on the `a5dee3a67` source plus scheduler correction produced
report SHA-256 `6214d459d6574c6cc92412c50f8aa0814766b30c38e17cc8c8fc7ab1d4468239`:

| Route | Sets | Compared | Equal | Refused sets |
| --- | ---: | ---: | ---: | ---: |
| XML → CF → XML | 20 | 4818 | 4817 | 0 |
| XML → File → XML | 4 | 4229 | 4228 | 0 |

All nine formerly unmeasured 1529 class sets were measured; the report lists
41 resolution records. The historical 1150 XML/CF standard-picture template
gap (#618) remains listed. The newly measurable 1529 XML/File route exposes
one real `CommonTemplates/CovCompositionStandardPictures/Ext/Template.xml`
difference. That gap must be fixed or otherwise explicitly resolved by actual
native evidence; it is not hidden by this scheduling change. The mandatory
matrix remains red until that difference is solved.

## Exact profile correction and baseline maintenance

An independent readback reproduced the 1529 File difference with an unnamed
release profile (4409/4410), and proved 4410/4410 with exact
`--platform=8.5.1.1529` at both ends. The separate exact 1150 composition control
matched 37/37. Manifest SHA-256
`d4a533746934bd5f6969ae46d2e3448e15676da2f5d663219c71cc748b111a38`.
The File gate now explicitly uses each set's build, as the CF gate already did.
This changes test routing, not the platform-owned namespace spellings.

Full remeasurement after that correction and the integrated WebSocket name
reservation: all eight tests passed, zero unexplained regressions and zero
whole-set refusals. XML/CF 4817/4818 (one historical 1150 #618 known gap),
XML/File 4229/4229, all 20 and 4 sets actually measured respectively. Report
SHA-256 `b19758442d16f151832de6db330da9e61c68e4201b88725196e602229311b954`.
Only then were the twelve completely resolved baseline set entries removed
from `round-trip.json`, using the report's 41 resolution records. The historical
1150 XML/CF #618 record remains unchanged. The scheduler, regression check,
family coverage requirement, focused two-build File test, and all required
workflows remain in place.
