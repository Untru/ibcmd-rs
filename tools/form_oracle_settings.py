"""The settings an element or an attribute keeps in a property bag (#1622).

Four measurements that need no metadata beyond one catalogue:

* a command button's parameter: a typed value in the button record;
* the source of a free-standing addition: a pair of the addition record;
* the settings of a document-typed form attribute: one pair each in the
  attribute's own bag;
* the parts of a dynamic list's `ListSettings`: pairs in the same bag.

The attribute probes carry the `<Settings>` element that the platform accepted:
`form_oracle_settings_shapes/` holds one file per document type, each a complete
`<Settings>` element with its own namespace declaration, and all three builds
(2.20, 2.21, 2.22) accepted the same file. The module reads those files and
normalises the whitespace between elements; the second variant of a probe
changes one value the platform was seen to store, so that the stored record is
proved to follow the XML.

Where the record should appear comes from the repository, not from the run yet:

* `crates/ibcmd-form-body/src/form_body.rs` -- a button parameter is stored as
  `{"#",<MDObjectRef type uuid>,<object uuid>}`, a chart attribute as
  `{0,1,"Chart",{"#",<chart type uuid>,...}}`, a Gantt chart, a graphical
  scheme, a planner and a spreadsheet document as the same wrapper with their
  own type uuid and payload, an addition's source as `{<table id>,<type>}` at
  `[19]` of the addition record;
* `crates/ibcmd-form-writer/src/dynamic_list.rs` -- the pair names of a
  dynamic list's bag and which `<ListSettings>` part produces each one;
* `crates/ibcmd-format-schema/src/form_commands.rs` and `builtin_types.rs` --
  the type uuids the values carry.

The places, the key names and the type codes below are expected until the scene
runs: a record of the run is what confirms them, so nothing here claims more.

The object uuid of a metadata reference is the one the import assigns, so a
record publishes the shape of such a value and never the uuid of one run. Names
are synthetic and Latin; nothing here comes from a real configuration.
"""

from __future__ import annotations

import re
from pathlib import Path

import form_oracle as fo
import form_oracle_rest as rest
import form_oracle_scenes as lists

SCENE = "settings"

#: The hosts of the document-typed attributes. Each maps to the `<Attribute>`
#: element, as the two list attribute hosts do, and stays a coordinate of its
#: own in the report: one host names one declaration, so seven attributes of
#: seven types are seven hosts.
ATTRIBUTES = {
    "ChartExtInfo.chart": "ChartSettingsAttribute",
    "GanttChartExtInfo.ganttChart": "GanttChartSettingsAttribute",
    "DendrogramExtInfo.dendrogram": "DendrogramSettingsAttribute",
    "PlannerExtInfo.plannerSettings": "PlannerSettingsAttribute",
    "GeographicalSchemaExtInfo.geographicalSchema": "GeographicalSchemaSettingsAttribute",
    "GraphicalSchemeExtInfo.graphicalScheme": "GraphicalSchemeSettingsAttribute",
    "SpreadsheetDocumentExtInfo.spreadsheetData": "SpreadsheetDocumentSettingsAttribute",
}

#: The addition element and the `<Type>` its source names.
ADDITIONS = {"SearchStringAddition": "SearchStringRepresentation",
             "ViewStatusAddition": "ViewStatusRepresentation",
             "SearchControlAddition": "SearchControl"}

#: The two tables a source can name, and the value table behind each one.
TABLES = (("ListTarget", "Rows", 1), ("SecondTarget", "OtherRows", 11))

#: The value type of a button parameter and of a type description.
OBJECT_REF = "fc01b5df-97fe-449b-83d4-218a090e681e"
TYPE_DESCRIPTION = "f5c65050-3bbb-11d5-b988-0050bae0a95d"

#: The declared host, XML tag, container and shape evidence of every measured
#: feature. `rest.inventory()` keeps these rows as `transient`, `not_stored` or
#: `supplement` until the scene replaces them.
FEATURES = {
    "Button.parameter": (("Button",), "Parameter", "", "repository"),
    "Addition.source": (tuple(ADDITIONS), "AdditionSource", "", "repository"),
    **{key: ((host,), "Settings", "", "repository") for key, host in ATTRIBUTES.items()},
    "DynamicListExtInfo.listSettings": ((lists.ATTRIBUTE,), "ListSettings", "Settings", "repository"),
}

ROOT_SHIFT = " The position is for this control and shifts with bag size and child count."
PLACES = {
    "Button.parameter": dict(
        place={"Button": ["[33]"]},
        note="The button record keeps the command parameter's typed value at [33]. An unset "
             "parameter is {\"U\"}; a metadata reference is {\"#\"," + OBJECT_REF
             + ",<uuid>} and a type description {\"#\"," + TYPE_DESCRIPTION + ",...}. The object "
             "uuid is the one the import assigns, so it is published as <uuid>."),
    "Addition.source": dict(
        place={kind: ["[19]"] for kind in ADDITIONS},
        note="The addition record keeps {<parent table id>,<type>} at [19], {-1,-1} when the "
             "addition names no source. Type: SearchStringRepresentation 0, "
             "ViewStatusRepresentation 1, SearchControl 2. The probe names one of two tables, "
             "so the first cell is proved to follow the XML."),
    "ChartExtInfo.chart": dict(
        place={"ChartSettingsAttribute": ["[14]"]},
        note="The attribute bag keeps key \"Chart\" with the accepted "
             "form_oracle_settings_shapes/Chart.xml as {\"#\","
             "3543ef08-3316-4f7e-9447-0cd0a1cbf1d5,<document>}."),
    "GanttChartExtInfo.ganttChart": dict(
        place={"GanttChartSettingsAttribute": ["[14]"]},
        note="The attribute bag keeps key \"GanttChart\" with the accepted "
             "form_oracle_settings_shapes/GanttChart.xml as {\"#\","
             "3a6e63bf-16aa-42eb-b48c-2fff9670ad2f,<document>}; the document nests the chart "
             "record. 2.22 exports one more member of it, <d4p1:intervalEditStep>, which 2.20 "
             "and 2.21 do not know, so only that build's fragment carries it."),
    "DendrogramExtInfo.dendrogram": dict(
        place={"DendrogramSettingsAttribute": ["[14]"]},
        note="The attribute bag keeps key \"Dendrogram\" with the accepted "
             "form_oracle_settings_shapes/Dendrogram.xml as {\"#\","
             "2957f638-fc52-4bbb-9bd5-614550730ca6,<document>}."),
    "PlannerExtInfo.plannerSettings": dict(
        place={"PlannerSettingsAttribute": ["[14]"]},
        note="The attribute bag keeps key \"Planner\" with the accepted "
             "form_oracle_settings_shapes/Planner.xml as {\"#\","
             "43dc7f37-5b1d-42a7-8f28-f545080d0255,<document>}."),
    "GeographicalSchemaExtInfo.geographicalSchema": dict(
        place={"GeographicalSchemaSettingsAttribute": ["[14]"]},
        note="The attribute bag keeps key \"GeographicalMap\" with the accepted "
             "form_oracle_settings_shapes/GeographicalSchema.xml as {\"#\","
             "95de81b0-81c3-4936-9dbb-6400e5c90378,<document>}. That document carries its "
             "settings as attributes of <Settings>."),
    "GraphicalSchemeExtInfo.graphicalScheme": dict(
        place={"GraphicalSchemeSettingsAttribute": ["[14]"]},
        note="The attribute bag keeps key \"Flowchart\" with the accepted "
             "form_oracle_settings_shapes/FlowchartContextType.xml as {\"#\","
             "4af83795-fc2a-48cd-9bea-ce665789a62c,<document>}."),
    "SpreadsheetDocumentExtInfo.spreadsheetData": dict(
        place={"SpreadsheetDocumentSettingsAttribute": ["[14]"]},
        note="The attribute bag keeps key \"Moxel\" with the accepted spreadsheet "
             "document as {\"#\",e603103e-a318-4edc-a014-b1c6cf94d49f,<document>}; the two "
             "variants differ in one cell's text."),
    "DynamicListExtInfo.listSettings": dict(
        place={lists.ATTRIBUTE: ["[14]"]},
        note="Keys: \"Filter\", \"Order\", \"Appearance\", \"Group\", "
             "\"GroupSelectedSettingId\", \"GroupSelectedSettingViewMode\" and "
             "\"GroupSelectedSettingPresentation\". The control spells the standard parts under "
             "the platform's default user setting ids and stores none of the seven. A "
             "<dcsset:filter> with an item adds Filter, a <dcsset:order> with an item adds "
             "Order, a <dcsset:conditionalAppearance> with an item adds Appearance, each a "
             "document of its own kind uuid. <dcsset:itemsViewMode> alone changes four entries "
             "at once: Group, GroupSelectedSettingId, GroupSelectedSettingViewMode and "
             "GroupSelectedSettingPresentation; a <dcsset:item "
             "xsi:type=\"dcsset:StructureItemGroup\"> with <dcsset:groupItems> does the same. "
             "<dcsset:itemsUserSettingID> alone, with the view mode Normal, stores nothing: the "
             "body equals the control. <dcsset:itemsUserSettingPresentation> needs "
             "xsi:type=\"v8:LocalStringType\"; without it the import refuses the form with an "
             "XDTO error. A bare <ListSettings/> makes the platform write all seven." + ROOT_SHIFT),
}


# ---------------------------------------------------------------------------
# Plan
# ---------------------------------------------------------------------------

def declarations(inventory):
    """Replace the rows of the measured features with scene rows."""
    missing = set(FEATURES) - set(inventory)
    if missing:
        raise ValueError("unknown scene feature: " + ", ".join(sorted(missing)))
    rows = {}
    for key, (hosts, tag, container, evidence) in FEATURES.items():
        row = rows[key] = dict(inventory[key], account="scene", scene=SCENE,
                               hosts=list(hosts), xmlTag=tag, shapeEvidence=evidence)
        row.pop("status", None)
        row.pop("reason", None)
        if container:
            row["container"] = container
    return rows


# ---------------------------------------------------------------------------
# Metadata: the one catalogue a reference and a list can name
# ---------------------------------------------------------------------------

def metadata(version):
    """The files the scene adds to the probe configuration, by kind and name."""
    return (("Catalog", lists.CATALOG, lists.catalog_xml(version, lists.CATALOG)),)


# ---------------------------------------------------------------------------
# The accepted settings of a document-typed attribute
# ---------------------------------------------------------------------------

#: The accepted `<Settings>` element of every document type, by file name.
SHAPES = Path(__file__).resolve().parent / "form_oracle_settings_shapes"

#: The file of a feature, and the one value of it that the platform was seen to
#: store as a change of the record.
SETTINGS_FILES = {
    "ChartExtInfo.chart": ("Chart", "chartType>Column3D", "chartType>Line"),
    "GanttChartExtInfo.ganttChart": ("GanttChart", "chartType>Column3D", "chartType>Line"),
    "DendrogramExtInfo.dendrogram": ("Dendrogram", "maxSeries>4", "maxSeries>7"),
    "PlannerExtInfo.plannerSettings": ("Planner", "displayTimeScaleWrapHeaders>true",
                                       "displayTimeScaleWrapHeaders>false"),
    "GeographicalSchemaExtInfo.geographicalSchema": ("GeographicalSchema",
                                                     '<d4p1:legend show="true"', '<d4p1:legend show="false"'),
    "GraphicalSchemeExtInfo.graphicalScheme": ("FlowchartContextType",
                                               "gridHorizontalStep>20", "gridHorizontalStep>30"),
}

#: The accepted spreadsheet document. The language block and the frame are the
#: platform's; the one cell's text is the value the second variant changes.
SPREADSHEET = ('<Settings xmlns:mxl="http://v8.1c.ru/8.2/data/spreadsheet" '
               'xsi:type="mxl:SpreadsheetDocument"><mxl:languageSettings>'
               '<mxl:currentLanguage>en</mxl:currentLanguage>'
               '<mxl:defaultLanguage>en</mxl:defaultLanguage><mxl:languageInfo>'
               '<mxl:id>en</mxl:id><mxl:code>English</mxl:code>'
               '<mxl:description>English</mxl:description></mxl:languageInfo>'
               '</mxl:languageSettings><mxl:columns><mxl:size>1</mxl:size></mxl:columns>'
               '<mxl:rowsItem><mxl:index>0</mxl:index><mxl:row><mxl:c><mxl:c><mxl:f>0</mxl:f>'
               '<mxl:tl><v8:item><v8:lang>en</v8:lang><v8:content>Alpha</v8:content>'
               '</v8:item></mxl:tl></mxl:c></mxl:c></mxl:row></mxl:rowsItem>'
               '<mxl:templateMode>true</mxl:templateMode>'
               '<mxl:defaultFormatIndex>1</mxl:defaultFormatIndex>'
               '<mxl:height>1</mxl:height><mxl:vgRows>1</mxl:vgRows>'
               '<mxl:format><mxl:width>72</mxl:width></mxl:format></Settings>')


def shape(name):
    """One accepted `<Settings>` element with the whitespace between elements removed."""
    text = (SHAPES / (name + ".xml")).read_text(encoding="utf-8-sig")
    return re.sub(r">\s+<", "><", text.strip())


def changed(text, old, new, name):
    """The same element with one value the platform was seen to store."""
    if old not in text:
        raise ValueError(f"{name}: {old!r} is not in the accepted fragment")
    return text.replace(old, new, 1)


def after(text, anchor, insert, name):
    """The same element with `insert` placed right after `anchor`."""
    if anchor not in text:
        raise ValueError(f"{name}: {anchor!r} is not in the accepted fragment")
    return text.replace(anchor, anchor + insert, 1)


#: The one element that 2.22 exports and the older builds do not know: the Gantt
#: chart carries it right after the interval text representation, and the
#: import of 2.20 and 2.21 refuses it, so it belongs to that version alone.
LATER_VERSION = (2, 22)
INTERVAL_EDIT_STEP = ("<d4p1:intervalTextRepresentation>Auto</d4p1:intervalTextRepresentation>",
                      "<d4p1:intervalEditStep>Auto</d4p1:intervalEditStep>")


def contents(version):
    """Two `<Settings>` elements per attribute feature: the file, then one change."""
    result = {}
    later = tuple(int(part) for part in version.split(".")) >= LATER_VERSION
    for key, (name, old, new) in SETTINGS_FILES.items():
        first = shape(name)
        if later and key == "GanttChartExtInfo.ganttChart":
            first = after(first, *INTERVAL_EDIT_STEP, name)
        result[key] = (first, changed(first, old, new, name))
    result["SpreadsheetDocumentExtInfo.spreadsheetData"] = (
        SPREADSHEET, changed(SPREADSHEET, ">Alpha<", ">Bravo<", "SpreadsheetDocument"))
    return result


# ---------------------------------------------------------------------------
# Probes
# ---------------------------------------------------------------------------

#: One hole in each complete form keeps every sibling fixed across a family.
HOLE = "<ProbeProperty/>"

COMMAND = "Form.Command.RunProbe"
PARAMETER_MDO = f'<Parameter xsi:type="xr:MDObjectRef">Catalog.{lists.CATALOG}</Parameter>'
PARAMETER_TYPE = (f'<Parameter xsi:type="v8:TypeDescription"><v8:Type>cfg:CatalogRef.'
                  f'{lists.CATALOG}</v8:Type></Parameter>')


def button_form(version, fragment):
    """A form command and the one button that runs it with a parameter."""
    item = ('<Button name="ProbeTarget" id="41"><Type>UsualButton</Type>'
            f'<CommandName>{COMMAND}</CommandName>{fragment}'
            '<ExtendedTooltip name="ProbeTargetET" id="42"/></Button>')
    command = '<Command name="RunProbe" id="51"><Action>RunProbe</Action></Command>'
    return fo.wrap_form_xml(version, child_items=item, commands=command)


def addition_form(version, kind, fragment):
    """Two tables and one free-standing addition of `kind`; `fragment` is its source."""
    addition = (rest.TEMPLATES[kind].replace('id="1"', 'id="41"')
                .replace('id="2"', 'id="42"').replace('id="3"', 'id="43"'))
    addition = addition.replace("<ContextMenu", fragment + "<ContextMenu", 1)
    tables = "".join(
        f'<Table name="{table}" id="{ident}"><DataPath>{rows}</DataPath>'
        f'<ContextMenu name="{table}CM" id="{ident + 1}"/>'
        f'<AutoCommandBar name="{table}CB" id="{ident + 2}"><Autofill>false</Autofill>'
        f'</AutoCommandBar><ExtendedTooltip name="{table}ET" id="{ident + 3}"/></Table>'
        for table, rows, ident in TABLES)
    attributes = "".join(
        f'<Attribute name="{rows}" id="{ident + 60}"><Type><v8:Type>v8:ValueTable</v8:Type>'
        f'</Type><Columns><Column name="Cell" id="{ident + 61}">'
        f'<Type><v8:Type>xs:string</v8:Type></Type></Column></Columns></Attribute>'
        for _, rows, ident in TABLES)
    return fo.wrap_form_xml(version, child_items=tables + addition, attributes=attributes)


def addition_source(kind, table):
    return f'<AdditionSource><Item>{table}</Item><Type>{ADDITIONS[kind]}</Type></AdditionSource>'


#: The document type of each attribute and the QName its `<v8:Type>` spells.
DECLARATIONS = {
    "ChartExtInfo.chart": ("d4p1", "http://v8.1c.ru/8.2/data/chart", "Chart"),
    "GanttChartExtInfo.ganttChart": ("d4p1", "http://v8.1c.ru/8.2/data/chart", "GanttChart"),
    "DendrogramExtInfo.dendrogram": ("d4p1", "http://v8.1c.ru/8.2/data/chart", "Dendrogram"),
    "PlannerExtInfo.plannerSettings": ("pl", "http://v8.1c.ru/8.3/data/planner", "Planner"),
    "GeographicalSchemaExtInfo.geographicalSchema":
        ("d4p1", "http://v8.1c.ru/8.2/data/geo", "GeographicalSchema"),
    "GraphicalSchemeExtInfo.graphicalScheme":
        ("d4p1", "http://v8.1c.ru/8.2/data/graphscheme", "FlowchartContextType"),
    "SpreadsheetDocumentExtInfo.spreadsheetData":
        ("mxl", "http://v8.1c.ru/8.2/data/spreadsheet", "SpreadsheetDocument"),
}


def attribute_form(version, key, fragment):
    """A form whose only attribute is of one document type; `fragment` is its settings."""
    prefix, namespace, kind = DECLARATIONS[key]
    attribute = ('<Attribute name="ProbeTarget" id="41"><Type>'
                 f'<v8:Type xmlns:{prefix}="{namespace}">{prefix}:{kind}</v8:Type></Type>'
                 f'{fragment}</Attribute>')
    return fo.wrap_form_xml(version, attributes=attribute)


# The standard parts of a dynamic list's `ListSettings`, under the platform's
# default user setting ids: spelled this way, the platform stores none of them.
FILTER_ID = "dfcece9d-5077-440b-b6b3-45a5cb4538eb"
ORDER_ID = "88619765-ccb3-46c6-ac52-38e9c992ebd4"
APPEARANCE_ID = "b75fecce-942b-4aed-abc9-e6a02e460fb3"
ITEMS_ID = "911b6018-f537-43e8-a417-da56b22f9aec"
#: The id and the presentation of the probes that give a part its own.
PROBE_ID = "11111111-2222-3333-4444-555555555551"

FILTER_ITEM = ('<dcsset:item xsi:type="dcsset:FilterItemComparison">'
               '<dcsset:left xsi:type="dcscor:Field">Code</dcsset:left>'
               '<dcsset:comparisonType>Equal</dcsset:comparisonType>'
               '<dcsset:right xsi:type="xs:string">{}</dcsset:right></dcsset:item>')
ORDER_ITEM = ('<dcsset:item xsi:type="dcsset:OrderItemField"><dcsset:field>Code</dcsset:field>'
              '<dcsset:orderType>{}</dcsset:orderType></dcsset:item>')
APPEARANCE_ITEM = ('<dcsset:item><dcsset:selection/><dcsset:filter/><dcsset:appearance>'
                   '<dcscor:item xsi:type="dcsset:SettingsParameterValue">'
                   '<dcscor:parameter>TextColor</dcscor:parameter>'
                   '<dcscor:value xsi:type="v8ui:Color">{}</dcscor:value>'
                   '</dcscor:item></dcsset:appearance></dcsset:item>')
GROUP_ITEM = ('<dcsset:item xsi:type="dcsset:StructureItemGroup"><dcsset:groupItems>'
              '<dcsset:item xsi:type="dcsset:GroupItemField"><dcsset:field>Code</dcsset:field>'
              '<dcsset:groupType>Items</dcsset:groupType>'
              '<dcsset:periodAdditionType>None</dcsset:periodAdditionType>'
              '<dcsset:periodAdditionBegin>00010101</dcsset:periodAdditionBegin>'
              '<dcsset:periodAdditionEnd>00010101</dcsset:periodAdditionEnd></dcsset:item>'
              '</dcsset:groupItems><dcsset:itemsUserSettingID>' + PROBE_ID
              + '</dcsset:itemsUserSettingID></dcsset:item>')
#: The presentation carries its type: without it the import refuses the whole
#: form with an XDTO error.
PRESENTATION = ('<dcsset:itemsUserSettingPresentation xsi:type="v8:LocalStringType">'
                '<v8:item><v8:lang>en</v8:lang><v8:content>{}</v8:content></v8:item>'
                '</dcsset:itemsUserSettingPresentation>')


def filter_slot(item=""):
    return ('<dcsset:filter>' + item + '<dcsset:viewMode>Normal</dcsset:viewMode>'
            f'<dcsset:userSettingID>{FILTER_ID}</dcsset:userSettingID></dcsset:filter>')


def order_slot(item=""):
    return ('<dcsset:order>' + item + '<dcsset:viewMode>Normal</dcsset:viewMode>'
            f'<dcsset:userSettingID>{ORDER_ID}</dcsset:userSettingID></dcsset:order>')


def appearance_slot(item=""):
    return ('<dcsset:conditionalAppearance>' + item
            + '<dcsset:viewMode>Normal</dcsset:viewMode>'
            f'<dcsset:userSettingID>{APPEARANCE_ID}</dcsset:userSettingID>'
            '</dcsset:conditionalAppearance>')


#: The slots of a `ListSettings` in document order; a group item and an items
#: presentation have no standard spelling.
LIST_STANDARD = {
    "filter": filter_slot(),
    "order": order_slot(),
    "appearance": appearance_slot(),
    "group": "",
    "itemsViewMode": '<dcsset:itemsViewMode>Normal</dcsset:itemsViewMode>',
    "itemsUserSettingID": f'<dcsset:itemsUserSettingID>{ITEMS_ID}</dcsset:itemsUserSettingID>',
    "itemsUserSettingPresentation": "",
}
LIST_ORDER = ("filter", "order", "appearance", "group", "itemsViewMode",
              "itemsUserSettingID", "itemsUserSettingPresentation")


def list_block(slot=None, value=""):
    """The standard `ListSettings` with the value of one slot replaced."""
    slots = dict(LIST_STANDARD)
    if slot:
        slots[slot] = value
    return "<ListSettings>" + "".join(slots[name] for name in LIST_ORDER) + "</ListSettings>"


def list_form(version, settings):
    """A dynamic list whose `ListSettings` is `settings`."""
    return lists.form_xml(version, dict(lists.SETTINGS_AUTOMATIC, ListSettings=settings),
                          lists.ATTRIBUTE)


#: The four entries the platform writes at once when the items view mode or the
#: group item changes.
GROUP_KEYS = ("Group", "GroupSelectedSettingId", "GroupSelectedSettingPresentation",
              "GroupSelectedSettingViewMode")


#: Every list probe: its label, the slot it replaces, the slot's new value, the
#: text that only the variant carries, and the pair keys the platform's answer
#: ties to it. An empty tuple means the probe names no key: `itemsUserSettingID`
#: alone stores nothing.
LIST_PROBES = (
    ("filterAlpha", "filter", filter_slot(FILTER_ITEM.format("AlphaValue")),
     FILTER_ITEM.format("AlphaValue"), ("Filter",)),
    ("filterBravo", "filter", filter_slot(FILTER_ITEM.format("BravoValue")),
     FILTER_ITEM.format("BravoValue"), ("Filter",)),
    ("orderAsc", "order", order_slot(ORDER_ITEM.format("Asc")),
     ORDER_ITEM.format("Asc"), ("Order",)),
    ("orderDesc", "order", order_slot(ORDER_ITEM.format("Desc")),
     ORDER_ITEM.format("Desc"), ("Order",)),
    ("appearanceRed", "appearance", appearance_slot(APPEARANCE_ITEM.format("#FF0000")),
     APPEARANCE_ITEM.format("#FF0000"), ("Appearance",)),
    ("appearanceGreen", "appearance", appearance_slot(APPEARANCE_ITEM.format("#00FF00")),
     APPEARANCE_ITEM.format("#00FF00"), ("Appearance",)),
    ("itemsViewMode", "itemsViewMode", '<dcsset:itemsViewMode>QuickAccess</dcsset:itemsViewMode>',
     '<dcsset:itemsViewMode>QuickAccess</dcsset:itemsViewMode>', GROUP_KEYS),
    ("itemsUserSettingID", "itemsUserSettingID",
     f'<dcsset:itemsUserSettingID>{PROBE_ID}</dcsset:itemsUserSettingID>',
     f'<dcsset:itemsUserSettingID>{PROBE_ID}</dcsset:itemsUserSettingID>', ()),
    ("itemsPresentation", "itemsUserSettingPresentation",
     PRESENTATION.format("Probe presentation"), PRESENTATION.format("Probe presentation"), GROUP_KEYS),
    ("group", "group", GROUP_ITEM, GROUP_ITEM, GROUP_KEYS),
)

#: The label of the probe that keeps no `<ListSettings>` part at all: the
#: platform then writes all seven entries.
LIST_EMPTY = "empty"

#: The pair keys each list probe is expected to add, for a reader of the scene:
#: the part names the key, never a position.
LIST_KEYS = {label: keys for label, _, _, _, keys in LIST_PROBES}
LIST_KEYS[LIST_EMPTY] = ("Filter", "Order", "Appearance", *GROUP_KEYS)


def list_conflict(rows):
    for row in rows:
        if row["status"] not in rest.SUCCESSFUL:
            continue
        label = row["label"]
        expected = sorted("[14][1]." + key for key in LIST_KEYS[label])
        actual = sorted(map(rest.bag_key, row.get("bagDiffs", ())))
        if actual != expected or row.get("diffs"):
            return f"{label}: expected {expected}, got {actual} and {len(row.get('diffs', []))} slot changes"


# ---------------------------------------------------------------------------
# Cases
# ---------------------------------------------------------------------------

def cases(plan, version):
    """Every case of the scene for one XML version, grouped by feature."""
    out = []

    def emit(key, host, label, fragment, control, variant, *, bags, evidence=None):
        row = plan[key]
        container = row.get("container", "")
        out.append(rest.Case(key, host, row["modelType"], row["xmlTag"], label, fragment,
                             control, variant, evidence=evidence or row["shapeEvidence"],
                             container=container, bags=bags,
                             redact=(OBJECT_REF,) if key == "Button.parameter" else ()))

    for key, label, fragment, evidence in (
            ("Button.parameter", "mdo", PARAMETER_MDO, "repository"),
            ("Button.parameter", "type", PARAMETER_TYPE, "candidate")):
        template = button_form(version, HOLE)
        emit(key, "Button", label, fragment, template.replace(HOLE, ""),
             template.replace(HOLE, fragment), bags=False, evidence=evidence)

    for kind in ADDITIONS:
        template = addition_form(version, kind, HOLE)
        for table, _, _ in TABLES:
            source = addition_source(kind, table)
            emit("Addition.source", kind, table, source, template.replace(HOLE, ""),
                 template.replace(HOLE, source), bags=False)

    for key, (first, second) in contents(version).items():
        template = attribute_form(version, key, HOLE)
        for label, block in (("first", first), ("second", second)):
            emit(key, ATTRIBUTES[key], label, block, template.replace(HOLE, ""),
                 template.replace(HOLE, block), bags=True)

    control = list_form(version, list_block())
    for label, slot, value, fragment, _ in LIST_PROBES:
        emit("DynamicListExtInfo.listSettings", lists.ATTRIBUTE, label, fragment, control,
             list_form(version, list_block(slot, value)), bags=True)
    emit("DynamicListExtInfo.listSettings", lists.ATTRIBUTE, LIST_EMPTY, "<ListSettings/>",
         control, list_form(version, "<ListSettings/>"), bags=True)

    missing = set(FEATURES) - {case.key for case in out}
    if missing:
        raise ValueError("scene features without a probe: " + ", ".join(sorted(missing)))
    for case in out:
        if case.fragment not in case.variant or case.fragment in case.control:
            raise ValueError("probe does not carry its shape: " + case.key + "/" + case.label)
    return out
