# Measure form scenes

## Why

The stage 1 collector measures a property only inside a host the synthetic
form already contains. 101 features stay `not_probed, reason: stage 2`
because the property is invalid without a metadata object: a dynamic list
needs a catalogue, a list form and a table bound to it. Probing them inside
the stage 1 base configuration would change the input XML of every existing
case and invalidate the evidence that is reused by content hash.

## What changes

Add a scene layer beside the stage 1 planner: a synthetic metadata addition
plus one complete control form in which the scene's properties are valid.
The first scene measures the 24 features of `DynamicListExtInfo`,
`DynamicListTableExtInfo` and `DynamicListFormExtInfo.groupList`.

A scene keeps its own work directory, its own probes and its own report, and
leaves the stage 1 plan, the stage 1 inputs and the committed reference data
untouched. `--scene` selects it; without the option the collector plans and
runs exactly what it planned and ran before.

The first collection on 8.3.27.2214, 8.5.1.1621 and 8.5.4.2145 showed that the
settings of a list are stored as a property bag: a named bag at member 14 of
the attribute record, and a numbered inline bag at member 54 of a table record
whose record goes on behind it. Three of the values are stored as an XML
document inside a base64 value. The report reads a bag by pair key and a
document by element, so a change no longer appears as a position that moves
with every inserted pair.
