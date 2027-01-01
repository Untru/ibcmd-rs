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

The settings of a dynamic list are not a positional layout. The platform
stores two bag shapes, and both are read by their own structure:

* a **named bag** is its own list, `{0,<count>,"Name",<value>,…}`: member 0 is
  a leading number, member 1 the count, then a string name and a typed value
  in turn. The width is exactly `2 + 2 * count`. A dynamic list attribute
  keeps its settings this way at member 14 of its record;
* a **numbered bag** sits inline in a longer record, `<count>,<key>,<value>,…`:
  the count, then an ascending integer key and a typed value for every pair,
  and the rest of the record behind them. A table's properties are such a bag
  at member 54 of its record (the record goes on at 75 with `{0,1,0}`), and a
  form root's at member 18.

A typed value is a list led by one of the quoted type letters (`"S"`, `"N"`,
`"B"`, `"#"`, `"U"`, `"D"`, `"R"`, `"L"`). Only the count, the keys and the
values decide that a list is a bag — never the feature that stores it. The
inline search needs the same start on both sides, so a stray number does not
become a bag; an empty bag (count 0) on one side meets the pairs of the other;
two starts that both explain one change make the case `Uncertain` rather than
a guess.

Inside a bag the pairs are compared as a mapping: an inserted pair is one
added key with its own key, not a region that covers every later pair. A
change behind an inline bag is compared at its own place, without the shift
the grown bag causes. The record of a scene case reports `bagPath` (the
record-relative path of the list, `""` for the record itself), `bagStart` (the
member holding the count), `bagKey` (the name or the number of the pair) and
the wires of the value, in `bagPaths`, `bagControlByKey` and `bagValuesByKey`;
`slotPaths` keeps only the changes outside a bag.

Every bag key is linked with the feature that moved it, so a reader gets the
number → property table without parsing a position. The table is built only
from measured pairs, per host, in `bagKeyFeatures`; a key two features claim
is published as a list instead of a name.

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
not move. The flag is part of the archived case, so `reconstruct` and `build`
read the bags of a finished collection from the stored bodies without another
native run.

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
inputs and the report are the stage 1 ones. `merge-scenes` joins the built
reports of the separate scene directories into one
`form-oracle-scenes-<build>.json` per build and refuses a missing or repeated
scene.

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
`verify` does not support scene collections, so no scene has a repeat run on
the platform.

## Verdicts

Most stage 2 properties have no measured place. The plan gives each of them a
verdict instead of a position: `not_stored` (the body has no place for the
property's own value; a holder may keep its members in their own cells),
`derived` (the platform computes the value from other data; XML cannot set it,
and a place may be published) and `no_xml` (the import ignores the tag and the
export never writes it, so XML cannot carry the property). The verdict name is
used for both `account` and `status`. The four `*.type` features keep no
verdict because their type is the name of the host element, and the rows the
extension scene declares are supplied by that scene; without that scene those
six rows stay `not_probed` and are not published.

Only the combined plan replaces the rows stage 1 left without an account; a
single-scene plan keeps the rows it published before. The combined plan is what
`merge-scenes` reads, so each build's report carries the verdict of every row
that has no scene of its own.

A verdict that differs by build is published with the build's own verdict when
`merge-scenes` writes each build's report. The plan carries both verdicts by
build family, so a merged report never borrows another build's answer. A
`derived` row may name the place the platform computes the value from, in the
same shape as a measured place.
