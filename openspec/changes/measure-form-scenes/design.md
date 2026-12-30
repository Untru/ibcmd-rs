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

The first collection on the three supported builds settled the shapes the
repository could not prove:

* The record locator matches the measured name, so the element a case does not
  measure is named apart: the attribute of a table probe is `ListSource`, the
  table of an attribute probe is `ListTable`. Two records called
  `ProbeTarget` make every probe ambiguous.
* An attribute probe changes which fields the list offers, so its table has a
  `DataPath` to the list and no columns and no `RowPictureDataPath`: a column
  would point at a field the probe removed, and the platform refuses the
  import. A table probe keeps the full table.
* A key field and a key type belong to a manual query without a main table, so
  those probes run against a query that projects both key fields.
* A list names a manual query and a dynamic read, so even the control that
  names no table carries them.
* Both reference properties name an item of the form. A name no item declares
  is not a refusal: the platform stores the id it happens to spell, so a
  dangling probe measured an element it never named. Each property now has two
  probes over two real groups of the form.

## Property bags and stored documents

The settings of a dynamic list are not a positional layout. The attribute
record holds a property bag: a declared count, then a name and a typed value
in turn. The number and the place of the pairs depend on the fields in use, so
a positional index such as `[14][57][1]` is worthless to a reader.

A bag is recognized by its own structure — the declared count equals the
number of name/value pairs, every name is a string and every value is a typed
list — never by the feature that stores it. Inside a bag the pairs are
compared as a mapping: an inserted pair is one added key with its own name,
not a region that covers every later pair. The record of a scene case reports
`bagPath` (the position of the bag), `bagKey` (the name of the pair) and the
wires of the value, in `bagPaths`, `bagControlByKey` and `bagValuesByKey`;
`slotPaths` keeps only the changes outside a bag.

`calculatedFields`, `fields` and `parameters` are stored in the key
`ServerState` as base64 of a few header bytes followed by a
`<UniversalListServerOnlyState>` document; `Filter`, `Order`, `Group` and
`Appearance` frame a DCS document the same way. Such a value is decoded, its
XML trees are compared, and the changed elements are published as
`slim_element` structures with a path inside the document — never as XML text
and never as base64, which the corpus check forbids. The bytes in front of the
document are not decoded: they are reported as `header` with their length and
their hex.

A stage 1 case keeps its present positional record byte for byte: only a case
that declares `bags` is read this way, so the committed reference data does
not move.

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
starts in — so both catalogues are inserted rather than changed. It still
names its manual query and its dynamic read, and the platform may refuse the
combination for a reason of its own: a list without a table has nothing to
build an automatic query from.
A scene control keeps `MainAttribute` on its list attribute, and the native
attribute record must carry the attribute id for the stage 1 locator to find
it. A control with `ManualQuery=true` carries no `MainTable` — the proven
manual shape — so the `customQuery=false` probe may regenerate or drop
`QueryText`; the measurement reports that as an omission rather than a slot.
A scene collection has not yet been read back on the platform since the bags
and the documents were introduced: the fixture follows the layout the
collection reported, and the next native run is what confirms it.
