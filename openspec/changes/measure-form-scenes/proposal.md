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
