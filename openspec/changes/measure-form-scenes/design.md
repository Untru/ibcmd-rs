# Design

A scene is the smallest configuration in which a property is valid: extra
metadata objects and one control form. It is declared in
`tools/form_oracle_scenes.py`; `tools/form_oracle_rest.py` keeps the
machinery and gains a hook where a scene needs one. Nothing is copied: the
case, record location, diff, noise, screening, isolation, archive, build,
slim output and insertion points are the stage 1 ones.

## Declarations

A scene names its hosts as declarations, not as XML elements. `HOST_TAG`
maps a declaration to the element that carries it, so the stage 1 locators
(`target`, `record`, `expanded_names`) work unchanged while the report keeps
distinct `hostKind` values: `DynamicListAttribute` is the `Attribute` of the
form, `DynamicListTable` its `Table`, `DynamicListForm` the form itself.

A declaration that nests the property inside one intermediate element
records it in `Case.container`; the property is then read, compared and
exported inside that element. Stage 1 cases leave it empty, so their
archived inputs deserialize unchanged.

## Metadata

`write_metadata` adds the scene's objects to the configuration tree the base
writer produced, and refuses a configuration that already declares one of
them. The shape of a catalogue is the one the repository proves in
`tests/fixtures/native-evidence/**/seed/Catalogs/FilterProbe.xml`; the
`version` attribute follows the profile's XML version. Metadata is written
once per attempt, before the native import, so a scene collection stays a
single configuration for every probe.

## Probes

Every feature keeps exactly one control form: `summarize` rejects probes
whose controls differ, so a feature's values must share one baseline. A
property the writer omits at its default is probed by inserting it; a
property the writer always emits is probed by changing the value the control
already holds. Both booleans, every literal of an enum domain, two integers,
two catalogues, two queries and — for a structured property — one element
against none plus one element with a changed property.

The list attribute stores its properties in `<Settings xsi:type="DynamicList">`,
in the order `form_xml_order` declares; the table stores its own; the form
stores `GroupList` among its root children before `AutoCommandBar`. Names,
order and literals come from `crates/ibcmd-form-writer`,
`crates/ibcmd-format-schema` and the inner schema evidence, never from a
guess. A shape only one fixture shows (`TopLevelParent` as a reference) is a
candidate and carries an alternative, as in stage 1.

## Enum domains

A scene needs domains the collector may not have loaded. `declare_domains`
keeps an installed or previously measured domain and adds a repository-proven
one only when it is missing, with its source. The manifest records the
result, so a report says which literals a scene tried and why.

## Selection

`run --scene dynamic-list` plans only the scene's probes and collects them
into its own work directory; the manifest records the scene, and `build`
reads it from there and prints the scene in `pathBase`. A scene collection
supports `plan`, `run` and `build` only. Without `--scene` the plan, the
inputs and the report are the stage 1 ones.

## Known limits

A scene form is written under `CommonForms`, as every probe form is; a list
form of a catalogue would be a different container and is not proven here.
The `mainTable` control names no table — the state a new list attribute
starts in — so both catalogues are inserted rather than changed.
A scene control keeps `MainAttribute` on its list attribute, and the native
attribute record must carry the attribute id for the stage 1 locator to find
it. A control with `ManualQuery=true` carries no `MainTable` — the proven
manual shape — so the `customQuery=false` probe may regenerate or drop
`QueryText`; the measurement reports that as an omission rather than a slot.
