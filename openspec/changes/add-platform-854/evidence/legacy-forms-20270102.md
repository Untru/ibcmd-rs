# Legacy managed forms on 8.5.4.2145 (#1650)

## Which executable skipped the upgrade

The saved 8.5.4 comparison for `cf export` reported 5,360
different files out of 51,647 on each of two saves of the first input.
Both commands exited 0. The recorded comparison for the larger input
reported 7,676 differences out of 132,223 files and exit 2. Neither
comparison reported missing or extra files. These are file counts.

The Windows executable in that run had SHA-256
`644c496d9ce614fda5cb041e27ab8cbf1f45632b3ca04aea117bd564a6502862`.
The checkout log for build 53166538723 records commit `3ad40370c`.
At that commit, when the body supplied no 8.5 facts, only XML 2.21 ran the
upgrade. XML 2.22 returned the original XML, then changed the version
attribute. The embedded base form also gated the pass on 2.21.

Commit `981e6cf16` fixed both branches and added the 23-form CF digest
and adopted-form tests together. The failing build lacked that commit,
including both tests. The sample branch acquired it in `913ed7dc9`.
Build 53178072685 at `15679e2f4` includes it, as does `efff143c8`.
The newer executable has SHA-256
`d631ad7e5187612832d891504fa07921ff89e866736c6f497003432c5bf9e84e`.
Only the newer executable contains the XML 2.22 upgrade refusal code.
The counts above do not measure either newer revision.

The reader checks the layout root of each body, including an adopted
form's base. Revision 59 takes the 8.5 conversion and stored facts.
The legacy cases below have revision 50. They go directly from the
8.3.27 projection to the requested schema. The platform that last saved
the container does not determine the layout.

## Native comparison

Compare native 8.5.1.1621 and 8.5.4.2145 exports of the same inputs,
ignoring only the root XML version. The saved comparison groups forms by
their first differing line.

| Input | Forms | Equal | PictureColor omitted | intervalEditStep added |
| --- | ---: | ---: | ---: | ---: |
| A | 5,360 | 5,326 | 34 | 0 |
| B | 12,376 | 12,322 | 41 | 13 |
| Total | 17,736 | 17,648 | 75 | 13 |

The saved native control counts agree across the two dialects for every
property except PictureColor. TextColor counts are identical in both.

| Input | Control | Total | TextColor | TextColor then PictureColor in 2.21 | PictureColor in 2.22 |
| --- | --- | ---: | ---: | ---: | ---: |
| A | PictureDecoration | 3,764 | 29 | 29 | 0 |
| A | PictureField | 1,226 | 17 | 17 | 0 |
| B | PictureDecoration | 7,044 | 33 | 33 | 0 |
| B | PictureField | 2,351 | 23 | 23 | 0 |

On 2.21 all 102 copies matched TextColor. None of the 14,283 picture
controls without TextColor had PictureColor. Other control kinds had
14,889 TextColor elements and no PictureColor.

Rechecking the 27 representative pairs individually found 17 decorations
and 14 fields with TextColor, and 53 decorations and 11 fields without it.
All followed the rule. The other 83 controls with TextColor acquired no
PictureColor. After normalizing the root version, removing the 31 alias
lines from 2.21 and the single step line from 2.22, all 27 pairs were
byte-identical.

An explicit PictureColor already in the legacy projection survives the 2.21
upgrade. The 2.22 upgrade drops it: 8.5.4.2145 discards the property on load
and never emits it. This is a check on synthetic input. The measurements do
not establish a separate 8.3 storage slot for it. No new storage mapping or
change to native 8.5 body handling follows from these counts.

The Gantt setting belongs to a form attribute. In XML 2.22 the final child
of Settings with type `d4p1:GanttChart` is `d4p1:intervalEditStep`, directly
after `d4p1:intervalTextRepresentation`. All 13 forms had `Auto`.
The measured wrappers of revisions 18 and 19 have no step member.
Revision 20 carries its own code. A chart field or attribute type alone
does not create Settings. XML 2.20 and 2.21 omit the step.

## Regression inputs

The pinned 8.3.27.2214 corpus at `060e58e42` already contains the cases.
The table and both Gantt controls have layout revision 50. The chart with
settings has wrapper revision 19. The second chart has no settings.

- Export the managed forms CF and stage the same CF in an empty file
  infobase with 8.3.27.2214. Export the stage with 8.5.4.2145. Both use
  the 23-form native 8.5.4.2072 digest recorded for #1619.
- Export the form facets CF with 8.3.27.2214, 8.5.1.1621 and 8.5.4.2145.
  Compare the two Gantt forms with their original native XML and compare
  both upgrades including the exact position of the step.
- Export the adopted form with the XML 2.22 selector and 8.5.4.2145.
  Check the outer form and its embedded base separately.

These are regression expectations. The native totals above come from
the saved comparisons. No new full-tree digest or post-change parity
result is claimed.
