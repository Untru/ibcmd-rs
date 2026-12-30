#!/usr/bin/env python3
"""Synthetic scenes for the properties that need a metadata object (#1622).

A scene adds metadata to the probe configuration and one complete control form
in which the measured property is valid. The first scene measures the dynamic
list: the 24 features of `DynamicListExtInfo`, `DynamicListTableExtInfo` and
`DynamicListFormExtInfo`. Every other feature keeps its stage 1 plan and its
stage 1 input, so the existing evidence stays reusable by content hash.

Shapes come from the repository, never from a guess:

* `crates/ibcmd-form-writer/src/dynamic_list.rs` -- element names, child order
  and literals of a stored list's settings bag;
* `crates/ibcmd-format-schema/src/form_xml_order.rs` -- the child order of
  `<Settings xsi:type="DynamicList">`, of a `<Table>` and of the form root;
* `crates/ibcmd-form-body/src/form_body.rs` -- which elements the writer emits
  at all, and the default it omits;
* `crates/ibcmd-schema/data/platform-8.3.27-xml-2.20-dcs-inner-schema-evidence.json`
  -- the child order of a calculated field, a parameter and a field;
* `tests/fixtures/native-evidence/**/seed/Catalogs/FilterProbe/Forms/ListForm/Ext/Form.xml`
  -- a complete and valid list form, and `.../seed/Catalogs/FilterProbe.xml` --
  a catalogue with an attribute.

The scene ran on 8.3.27.2214, 8.5.1.1621 and 8.5.4.2145, and its answers are
part of the shapes here: the settings of a list are stored as a property bag
whose pairs are named, an attribute probe needs a table that names no field,
and both reference properties name an item of the form rather than an id.

A shape none of them proves is a candidate and carries an alternative, as in
stage 1. Names are synthetic and Latin; nothing here comes from a real
configuration.
"""

from __future__ import annotations

import uuid

import form_oracle as fo
import form_oracle_rest as rest

#: The scenes the collector offers, by the name `--scene` takes.
SCENES = ("dynamic-list",)
SCENE = SCENES[0]

#: Hosts of the dynamic list scene. A host names a declaration; the element
#: that carries it is shared with a stage 1 host and `rest.HOST_TAG` maps it.
ATTRIBUTE = "DynamicListAttribute"
TABLE = "DynamicListTable"
FORM = "DynamicListForm"

CATALOG = "FilterProbe"
OTHER_CATALOG = "OtherProbe"

#: The form item both reference properties name. The platform resolves the
#: name to the item's id, and a name no item declares becomes a dangling
#: reference to whatever element happens to carry that id.
GROUP = "SettingsGroup"
OTHER_GROUP = "OtherGroup"

#: The record locator matches the measured name, so the element a case does
#: not measure is named apart: the attribute of a table probe is `ListSource`,
#: the table of an attribute probe is `ListTable`. Two records called
#: `ProbeTarget` would make every probe ambiguous.
LIST_SOURCE = "ListSource"
LIST_TABLE = "ListTable"

EMPTY_REF = "00000000-0000-0000-0000-000000000000"
OTHER_REF = "11111111-1111-1111-1111-111111111111"


#: Queries over the scene's catalogue. The configuration's script variant is
#: English, so the texts are English too.
QUERY_A = "SELECT ProbeTarget.Ref AS Ref FROM Catalog.FilterProbe AS ProbeTarget"
QUERY_B = ("SELECT ProbeTarget.Ref AS Ref, ProbeTarget.Description AS Description "
           "FROM Catalog.FilterProbe AS ProbeTarget")
QUERY_C = ("SELECT ProbeTarget.Ref AS Ref FROM Catalog.FilterProbe AS ProbeTarget "
           "WHERE ProbeTarget.DeletionMark = FALSE")

#: The declared host, XML tag and shape evidence of every measured feature.
#: `rest.inventory()` keeps these rows as `not_probed` until the scene replaces
#: them, so the stage 1 plan and its inputs stay untouched.
FEATURES = {
    "DynamicListExtInfo.autoFillAvailableFields": (ATTRIBUTE, "AutoFillAvailableFields", "repository"),
    "DynamicListExtInfo.autoSaveUserSettings": (ATTRIBUTE, "AutoSaveUserSettings", "repository"),
    "DynamicListExtInfo.calculatedFields": (ATTRIBUTE, "CalculatedField", "repository"),
    "DynamicListExtInfo.customQuery": (ATTRIBUTE, "ManualQuery", "repository"),
    "DynamicListExtInfo.dynamicDataRead": (ATTRIBUTE, "DynamicDataRead", "repository"),
    "DynamicListExtInfo.fields": (ATTRIBUTE, "Field", "repository"),
    "DynamicListExtInfo.getInvisibleFieldPresentations": (ATTRIBUTE, "GetInvisibleFieldPresentations", "repository"),
    "DynamicListExtInfo.keyField": (ATTRIBUTE, "KeyField", "repository"),
    "DynamicListExtInfo.keyType": (ATTRIBUTE, "KeyType", "repository"),
    "DynamicListExtInfo.mainTable": (ATTRIBUTE, "MainTable", "repository"),
    "DynamicListExtInfo.parameters": (ATTRIBUTE, "Parameter", "repository"),
    "DynamicListExtInfo.queryText": (ATTRIBUTE, "QueryText", "repository"),
    "DynamicListFormExtInfo.groupList": (FORM, "GroupList", "repository"),
    "DynamicListTableExtInfo.allowGettingCurrentRowURL": (TABLE, "AllowGettingCurrentRowURL", "repository"),
    "DynamicListTableExtInfo.allowRootChoice": (TABLE, "AllowRootChoice", "repository"),
    "DynamicListTableExtInfo.autoRefresh": (TABLE, "AutoRefresh", "repository"),
    "DynamicListTableExtInfo.autoRefreshPeriod": (TABLE, "AutoRefreshPeriod", "repository"),
    "DynamicListTableExtInfo.choiceFoldersAndItems": (TABLE, "ChoiceFoldersAndItems", "repository"),
    "DynamicListTableExtInfo.period": (TABLE, "Period", "repository"),
    "DynamicListTableExtInfo.restoreCurrentRow": (TABLE, "RestoreCurrentRow", "repository"),
    "DynamicListTableExtInfo.showRoot": (TABLE, "ShowRoot", "repository"),
    # Only `xsi:nil="true"` is proved for a table's parent; a reference value is
    # a candidate.
    "DynamicListTableExtInfo.topLevelParent": (TABLE, "TopLevelParent", "candidate"),
    "DynamicListTableExtInfo.updateOnDataChange": (TABLE, "UpdateOnDataChange", "repository"),
    "DynamicListTableExtInfo.userSettingsGroup": (TABLE, "UserSettingsGroup", "repository"),
}

#: The literals the repository proves for the domains the collector does not
#: load. An installed EDT installation replaces them.
FALLBACK_DOMAINS = {
    "DynamicListKeyType": (
        ["Auto", "FieldValue", "RowKey", "RowNumber"],
        "writer: crates/ibcmd-form-writer/src/dynamic_list.rs KeyType"),
    "FoldersAndItemsUse": (
        ["Items", "Folders", "FoldersAndItems"],
        "writer: crates/ibcmd-form-schema/src/lib.rs table_choice_folders_and_items_bag_value"),
    "UpdateOnDataChange": (
        ["Auto", "DontUpdate"],
        "writer: crates/ibcmd-form-writer/src/lib.rs FormXmlUpdateOnDataChange"),
    "StandardPeriod": (
        ["Custom", "LastMonth"],
        "fixtures: tests/fixtures/**/Form.xml v8:StandardPeriodVariant"),
}


def _uuid(key):
    return str(uuid.uuid5(uuid.NAMESPACE_URL, "form-oracle-scene/" + key))


# ---------------------------------------------------------------------------
# Metadata: two catalogues the list can be built over
# ---------------------------------------------------------------------------

STANDARD_ATTRIBUTES = (
    ("PredefinedDataName", "TransformValues"),
    ("Predefined", "TransformValues"),
    ("Ref", "TransformValues"),
    ("DeletionMark", "TransformValues"),
    ("IsFolder", "TransformValues"),
    ("Owner", "Deny"),
    ("Parent", "TransformValues"),
    ("Description", "TransformValues"),
    ("Code", "TransformValues"),
)

CATALOG_ATTRIBUTES = ("SortKey", "Note")


def _standard_attribute(name, reduction):
    return (
        f'\t\t\t\t<xr:StandardAttribute name="{name}">\n'
        '\t\t\t\t\t<xr:LinkByType/>\n'
        '\t\t\t\t\t<xr:FillChecking>DontCheck</xr:FillChecking>\n'
        '\t\t\t\t\t<xr:MultiLine>false</xr:MultiLine>\n'
        '\t\t\t\t\t<xr:FillFromFillingValue>false</xr:FillFromFillingValue>\n'
        '\t\t\t\t\t<xr:CreateOnInput>Auto</xr:CreateOnInput>\n'
        f'\t\t\t\t\t<xr:TypeReductionMode>{reduction}</xr:TypeReductionMode>\n'
        '\t\t\t\t\t<xr:MaxValue xsi:nil="true"/>\n'
        '\t\t\t\t\t<xr:ToolTip/>\n'
        '\t\t\t\t\t<xr:ExtendedEdit>false</xr:ExtendedEdit>\n'
        '\t\t\t\t\t<xr:Format/>\n'
        '\t\t\t\t\t<xr:ChoiceForm/>\n'
        '\t\t\t\t\t<xr:QuickChoice>Auto</xr:QuickChoice>\n'
        '\t\t\t\t\t<xr:ChoiceHistoryOnInput>Auto</xr:ChoiceHistoryOnInput>\n'
        '\t\t\t\t\t<xr:EditFormat/>\n'
        '\t\t\t\t\t<xr:PasswordMode>false</xr:PasswordMode>\n'
        '\t\t\t\t\t<xr:DataHistory>Use</xr:DataHistory>\n'
        '\t\t\t\t\t<xr:MarkNegatives>false</xr:MarkNegatives>\n'
        '\t\t\t\t\t<xr:MinValue xsi:nil="true"/>\n'
        '\t\t\t\t\t<xr:Synonym/>\n'
        '\t\t\t\t\t<xr:Comment/>\n'
        '\t\t\t\t\t<xr:FullTextSearch>Use</xr:FullTextSearch>\n'
        '\t\t\t\t\t<xr:ChoiceParameterLinks/>\n'
        '\t\t\t\t\t<xr:FillValue xsi:nil="true"/>\n'
        '\t\t\t\t\t<xr:Mask/>\n'
        '\t\t\t\t\t<xr:ChoiceParameters/>\n'
        '\t\t\t\t</xr:StandardAttribute>'
    )


def _catalog_attribute(name, owner):
    return (
        f'\t\t\t<Attribute uuid="{_uuid(owner + "/attribute/" + name)}">\n'
        '\t\t\t\t<Properties>\n'
        f'\t\t\t\t\t<Name>{name}</Name>\n'
        '\t\t\t\t\t<Synonym/>\n'
        '\t\t\t\t\t<Comment/>\n'
        '\t\t\t\t\t<Type>\n'
        '\t\t\t\t\t\t<v8:Type>xs:string</v8:Type>\n'
        '\t\t\t\t\t\t<v8:StringQualifiers>\n'
        '\t\t\t\t\t\t\t<v8:Length>20</v8:Length>\n'
        '\t\t\t\t\t\t\t<v8:AllowedLength>Variable</v8:AllowedLength>\n'
        '\t\t\t\t\t\t</v8:StringQualifiers>\n'
        '\t\t\t\t\t</Type>\n'
        '\t\t\t\t\t<PasswordMode>false</PasswordMode>\n'
        '\t\t\t\t\t<Format/>\n'
        '\t\t\t\t\t<EditFormat/>\n'
        '\t\t\t\t\t<ToolTip/>\n'
        '\t\t\t\t\t<MarkNegatives>false</MarkNegatives>\n'
        '\t\t\t\t\t<Mask/>\n'
        '\t\t\t\t\t<MultiLine>false</MultiLine>\n'
        '\t\t\t\t\t<ExtendedEdit>false</ExtendedEdit>\n'
        '\t\t\t\t\t<MinValue xsi:nil="true"/>\n'
        '\t\t\t\t\t<MaxValue xsi:nil="true"/>\n'
        '\t\t\t\t\t<FillFromFillingValue>false</FillFromFillingValue>\n'
        '\t\t\t\t\t<FillValue xsi:type="xs:string"/>\n'
        '\t\t\t\t\t<FillChecking>DontCheck</FillChecking>\n'
        '\t\t\t\t\t<ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems>\n'
        '\t\t\t\t\t<ChoiceParameterLinks/>\n'
        '\t\t\t\t\t<ChoiceParameters/>\n'
        '\t\t\t\t\t<QuickChoice>Auto</QuickChoice>\n'
        '\t\t\t\t\t<CreateOnInput>Auto</CreateOnInput>\n'
        '\t\t\t\t\t<ChoiceForm/>\n'
        '\t\t\t\t\t<LinkByType/>\n'
        '\t\t\t\t\t<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>\n'
        '\t\t\t\t\t<Use>ForItem</Use>\n'
        '\t\t\t\t\t<Indexing>DontIndex</Indexing>\n'
        '\t\t\t\t\t<FullTextSearch>Use</FullTextSearch>\n'
        '\t\t\t\t\t<DataHistory>Use</DataHistory>\n'
        '\t\t\t\t</Properties>\n'
        '\t\t\t</Attribute>'
    )


def catalog_xml(version, name):
    """One hierarchical catalogue with two attributes, as the dump writes it."""
    generated = "".join(
        f'\t\t\t<xr:GeneratedType name="Catalog{category}.{name}" category="{category}">\n'
        f'\t\t\t\t<xr:TypeId>{_uuid(name + "/" + category + "/type")}</xr:TypeId>\n'
        f'\t\t\t\t<xr:ValueId>{_uuid(name + "/" + category + "/value")}</xr:ValueId>\n'
        '\t\t\t</xr:GeneratedType>'
        for category in ("Object", "Ref", "Selection", "List", "Manager"))
    standard = "\n".join(_standard_attribute(n, r) for n, r in STANDARD_ATTRIBUTES)
    attributes = "\n".join(_catalog_attribute(a, name) for a in CATALOG_ATTRIBUTES)
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" '
        'xmlns:app="http://v8.1c.ru/8.2/managed-application/core" '
        'xmlns:cfg="http://v8.1c.ru/8.1/data/enterprise/current-config" '
        'xmlns:v8="http://v8.1c.ru/8.1/data/core" '
        'xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" '
        'xmlns:xs="http://www.w3.org/2001/XMLSchema" '
        'xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" '
        f'version="{version}">\n'
        f'\t<Catalog uuid="{_uuid(name)}">\n'
        '\t\t<InternalInfo>\n'
        f'{generated}\n'
        '\t\t</InternalInfo>\n'
        '\t\t<Properties>\n'
        f'\t\t\t<Name>{name}</Name>\n'
        '\t\t\t<Synonym/>\n'
        '\t\t\t<Comment/>\n'
        '\t\t\t<Hierarchical>true</Hierarchical>\n'
        '\t\t\t<HierarchyType>HierarchyFoldersAndItems</HierarchyType>\n'
        '\t\t\t<LimitLevelCount>false</LimitLevelCount>\n'
        '\t\t\t<LevelCount>2</LevelCount>\n'
        '\t\t\t<FoldersOnTop>true</FoldersOnTop>\n'
        '\t\t\t<UseStandardCommands>true</UseStandardCommands>\n'
        '\t\t\t<Owners/>\n'
        '\t\t\t<SubordinationUse>ToItems</SubordinationUse>\n'
        '\t\t\t<CodeLength>9</CodeLength>\n'
        '\t\t\t<DescriptionLength>25</DescriptionLength>\n'
        '\t\t\t<CodeType>String</CodeType>\n'
        '\t\t\t<CodeAllowedLength>Variable</CodeAllowedLength>\n'
        '\t\t\t<CodeSeries>WholeCatalog</CodeSeries>\n'
        '\t\t\t<CheckUnique>false</CheckUnique>\n'
        '\t\t\t<Autonumbering>true</Autonumbering>\n'
        '\t\t\t<DefaultPresentation>AsDescription</DefaultPresentation>\n'
        '\t\t\t<StandardAttributes>\n'
        f'{standard}\n'
        '\t\t\t</StandardAttributes>\n'
        '\t\t\t<Characteristics/>\n'
        '\t\t\t<PredefinedDataUpdate>Auto</PredefinedDataUpdate>\n'
        '\t\t\t<EditType>InDialog</EditType>\n'
        '\t\t\t<QuickChoice>false</QuickChoice>\n'
        '\t\t\t<ChoiceMode>BothWays</ChoiceMode>\n'
        '\t\t\t<InputByString>\n'
        f'\t\t\t\t<xr:Field>Catalog.{name}.StandardAttribute.Description</xr:Field>\n'
        f'\t\t\t\t<xr:Field>Catalog.{name}.StandardAttribute.Code</xr:Field>\n'
        '\t\t\t</InputByString>\n'
        '\t\t\t<SearchStringModeOnInputByString>Begin</SearchStringModeOnInputByString>\n'
        '\t\t\t<FullTextSearchOnInputByString>DontUse</FullTextSearchOnInputByString>\n'
        '\t\t\t<ChoiceDataGetModeOnInputByString>Directly</ChoiceDataGetModeOnInputByString>\n'
        '\t\t\t<DefaultObjectForm/>\n'
        '\t\t\t<DefaultFolderForm/>\n'
        '\t\t\t<DefaultListForm/>\n'
        '\t\t\t<DefaultChoiceForm/>\n'
        '\t\t\t<DefaultFolderChoiceForm/>\n'
        '\t\t\t<AuxiliaryObjectForm/>\n'
        '\t\t\t<AuxiliaryFolderForm/>\n'
        '\t\t\t<AuxiliaryListForm/>\n'
        '\t\t\t<AuxiliaryChoiceForm/>\n'
        '\t\t\t<AuxiliaryFolderChoiceForm/>\n'
        '\t\t\t<IncludeHelpInContents>false</IncludeHelpInContents>\n'
        '\t\t\t<BasedOn/>\n'
        '\t\t\t<DataLockFields/>\n'
        '\t\t\t<DataLockControlMode>Automatic</DataLockControlMode>\n'
        '\t\t\t<FullTextSearch>Use</FullTextSearch>\n'
        '\t\t\t<ObjectPresentation/>\n'
        '\t\t\t<ExtendedObjectPresentation/>\n'
        '\t\t\t<ListPresentation/>\n'
        '\t\t\t<ExtendedListPresentation/>\n'
        '\t\t\t<Explanation/>\n'
        '\t\t\t<CreateOnInput>DontUse</CreateOnInput>\n'
        '\t\t\t<ChoiceHistoryOnInput>Auto</ChoiceHistoryOnInput>\n'
        '\t\t\t<DataHistory>DontUse</DataHistory>\n'
        '\t\t\t<UpdateDataHistoryImmediatelyAfterWrite>false</UpdateDataHistoryImmediatelyAfterWrite>\n'
        '\t\t\t<ExecuteAfterWriteDataHistoryVersionProcessing>false</ExecuteAfterWriteDataHistoryVersionProcessing>\n'
        '\t\t</Properties>\n'
        '\t\t<ChildObjects>\n'
        f'{attributes}\n'
        '\t\t</ChildObjects>\n'
        '\t</Catalog>\n'
        '</MetaDataObject>\n'
    )


def metadata(version):
    """The files a scene adds to the probe configuration, by relative path."""
    return {f"Catalogs/{name}.xml": catalog_xml(version, name)
            for name in (CATALOG, OTHER_CATALOG)}


def write_metadata(src_dir, version):
    """Add the scene's metadata to a configuration tree the base writer made."""
    for name, text in metadata(version).items():
        path = src_dir / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8-sig")
    config = src_dir / "Configuration.xml"
    xml = config.read_text(encoding="utf-8-sig")
    refs = "".join(f"<Catalog>{name}</Catalog>" for name in (CATALOG, OTHER_CATALOG))
    if "<Catalog>" in xml or "<ChildObjects>" not in xml:
        raise ValueError("unexpected probe configuration")
    config.write_text(xml.replace("<ChildObjects>", "<ChildObjects>" + refs, 1), encoding="utf-8-sig")


# ---------------------------------------------------------------------------
# The control form: a list attribute and the table bound to it
# ---------------------------------------------------------------------------

#: The settings children in the order the format schema declares them.
SETTINGS_ORDER = (
    "AutoFillAvailableFields", "ManualQuery", "DynamicDataRead", "QueryText",
    "Field", "CalculatedField", "Parameter", "MainTable", "KeyType", "KeyField",
    "AutoSaveUserSettings", "GetInvisibleFieldPresentations", "ListSettings",
)

#: The table's children in the order the format schema declares them.
TABLE_ORDER = (
    "CommandBarLocation", "DataPath", "RowPictureDataPath", "AutoRefresh",
    "AutoRefreshPeriod", "Period", "ChoiceFoldersAndItems", "RestoreCurrentRow",
    "TopLevelParent", "ShowRoot", "AllowRootChoice", "UpdateOnDataChange",
    "UserSettingsGroup", "AllowGettingCurrentRowURL",
)

PERIOD_CUSTOM = (
    '<Period>\n'
    '\t<v8:variant xsi:type="v8:StandardPeriodVariant">Custom</v8:variant>\n'
    '\t<v8:startDate>0001-01-01T00:00:00</v8:startDate>\n'
    '\t<v8:endDate>0001-01-01T00:00:00</v8:endDate>\n'
    '</Period>'
)

#: The period probes the platform answered. `Custom` carries two different
#: real dates, so both dates are stored and a change of either one is visible.
#: `LastMonth` carries no dates at all: the platform derives them, and the
#: empty pair only made it store `Custom` and change nothing. A date the
#: platform drops stays reported as dropped, never as a measured slot.
PERIOD_PROBES = {
    "Custom": (
        '<Period>\n'
        '\t<v8:variant xsi:type="v8:StandardPeriodVariant">Custom</v8:variant>\n'
        '\t<v8:startDate>2020-01-01T00:00:00</v8:startDate>\n'
        '\t<v8:endDate>2020-02-01T00:00:00</v8:endDate>\n'
        '</Period>'),
    "LastMonth": (
        '<Period>\n'
        '\t<v8:variant xsi:type="v8:StandardPeriodVariant">LastMonth</v8:variant>\n'
        '</Period>'),
}

TABLE_DEFAULTS = {
    "CommandBarLocation": "<CommandBarLocation>None</CommandBarLocation>",
    "AutoRefresh": "<AutoRefresh>false</AutoRefresh>",
    "AutoRefreshPeriod": "<AutoRefreshPeriod>60</AutoRefreshPeriod>",
    "Period": PERIOD_CUSTOM,
    "ChoiceFoldersAndItems": "<ChoiceFoldersAndItems>Items</ChoiceFoldersAndItems>",
    "RestoreCurrentRow": "<RestoreCurrentRow>false</RestoreCurrentRow>",
    "TopLevelParent": '<TopLevelParent xsi:nil="true"/>',
    "ShowRoot": "<ShowRoot>true</ShowRoot>",
    "AllowRootChoice": "<AllowRootChoice>false</AllowRootChoice>",
    "UpdateOnDataChange": "<UpdateOnDataChange>Auto</UpdateOnDataChange>",
    "AllowGettingCurrentRowURL": "<AllowGettingCurrentRowURL>true</AllowGettingCurrentRowURL>",
}


def _additions(name):
    """The table's own children and additions, after the properties."""
    return (
        f'<ContextMenu name="{name}ContextMenu" id="2"/>',
        f'<AutoCommandBar name="{name}CommandBar" id="3"><Autofill>false</Autofill></AutoCommandBar>',
        f'<ExtendedTooltip name="{name}ExtendedTooltip" id="4"/>',
        f'<SearchStringAddition name="{name}SearchString" id="5">\n'
        f'\t<AdditionSource>\n\t\t<Item>{name}</Item>\n\t\t<Type>SearchStringRepresentation</Type>\n'
        f'\t</AdditionSource>\n\t<ContextMenu name="{name}SearchStringContextMenu" id="6"/>\n'
        f'\t<ExtendedTooltip name="{name}SearchStringExtendedTooltip" id="7"/>\n'
        '</SearchStringAddition>',
        f'<ViewStatusAddition name="{name}ViewStatus" id="8">\n'
        f'\t<AdditionSource>\n\t\t<Item>{name}</Item>\n\t\t<Type>ViewStatusRepresentation</Type>\n'
        f'\t</AdditionSource>\n\t<ContextMenu name="{name}ViewStatusContextMenu" id="9"/>\n'
        f'\t<ExtendedTooltip name="{name}ViewStatusExtendedTooltip" id="10"/>\n'
        '</ViewStatusAddition>',
        f'<SearchControlAddition name="{name}SearchControl" id="11">\n'
        f'\t<AdditionSource>\n\t\t<Item>{name}</Item>\n\t\t<Type>SearchControl</Type>\n'
        f'\t</AdditionSource>\n\t<ContextMenu name="{name}SearchControlContextMenu" id="12"/>\n'
        f'\t<ExtendedTooltip name="{name}SearchControlExtendedTooltip" id="13"/>\n'
        '</SearchControlAddition>',
    )


#: One label field per catalogue field the list offers.
TABLE_COLUMNS = (
    ("Description", 14, 15, 16),
    ("Code", 17, 18, 19),
    ("SortKey", 20, 21, 22),
    ("Note", 23, 24, 25),
)

#: The items the two reference properties name. Both exist in every control,
#: so a probe only changes which one it refers to.
GROUP_ITEMS = (
    f'<UsualGroup name="{GROUP}" id="27"/>',
    f'<UsualGroup name="{OTHER_GROUP}" id="28"/>',
)

ATTRIBUTE_ID = "26"


def _carry(text, indent):
    """Indent every line but the first, which the caller's template places."""
    return text.replace("\n", "\n" + indent)


def _settings_block(values):
    lines = [values[name] for name in SETTINGS_ORDER if values.get(name)]
    return ('<Settings xsi:type="DynamicList">\n' + _carry("\n".join(lines), "\t")
            + "\n</Settings>")


def _table_block(name, list_name, overrides=None, columns=True):
    """The table bound to the list; `columns` adds one field per catalogue field."""
    values = dict(TABLE_DEFAULTS, DataPath=f"<DataPath>{list_name}</DataPath>")
    if columns:
        values["RowPictureDataPath"] = (
            f"<RowPictureDataPath>{list_name}.DefaultPicture</RowPictureDataPath>")
    values.update(overrides or {})
    lines = [values[key] for key in TABLE_ORDER if values.get(key)]
    lines.extend(_additions(name))
    if columns:
        items = "\n".join(
            f'<LabelField name="{field}" id="{id}">\n'
            f'\t<DataPath>{list_name}.{field}</DataPath>\n'
            f'\t<ContextMenu name="{field}ContextMenu" id="{menu}"/>\n'
            f'\t<ExtendedTooltip name="{field}ExtendedTooltip" id="{tip}"/>\n'
            '</LabelField>'
            for field, id, menu, tip in TABLE_COLUMNS)
        lines.append('<ChildItems>\n' + _carry(items, "\t") + "\n</ChildItems>")
    return (f'<Table name="{name}" id="1">\n' + _carry("\n".join(lines), "\t")
            + "\n</Table>")


def _attribute_block(name, settings):
    return ('<Attribute name="' + name + '" id="' + ATTRIBUTE_ID + '">\n'
            '\t<Type>\n\t\t<v8:Type>cfg:DynamicList</v8:Type>\n\t</Type>\n'
            '\t<MainAttribute>true</MainAttribute>\n'
            '\t' + _carry(_settings_block(settings), "\t") + "\n</Attribute>")


def form_xml(version, settings, host, table=None, root=""):
    """A complete list form: the attribute, the table and the groups it names.

    Only the element a case measures carries the name its record locator
    looks for, so the two records of one form never collide. An attribute
    probe also needs a table that names no field: its probes change which
    fields the list offers, and a column or a row picture would then point at
    a field that no longer exists and the platform refuses the import.
    """
    attribute_probe = host == ATTRIBUTE
    list_name = "ProbeTarget" if attribute_probe else LIST_SOURCE
    table_name = LIST_TABLE if attribute_probe else "ProbeTarget"
    items = (_table_block(table_name, list_name, table, columns=not attribute_probe)
             + "\n" + "\n".join(GROUP_ITEMS))
    return fo.wrap_form_xml(
        version, root_props="\t" + root if root else "",
        child_items="\t\t" + _carry(items, "\t\t"),
        attributes="\t\t" + _carry(_attribute_block(list_name, settings), "\t\t"))


SETTINGS_AUTOMATIC = {
    "ManualQuery": "<ManualQuery>false</ManualQuery>",
    "DynamicDataRead": "<DynamicDataRead>true</DynamicDataRead>",
    "MainTable": f"<MainTable>Catalog.{CATALOG}</MainTable>",
    "ListSettings": "<ListSettings/>",
}

SETTINGS_MANUAL = {
    "ManualQuery": "<ManualQuery>true</ManualQuery>",
    "DynamicDataRead": "<DynamicDataRead>true</DynamicDataRead>",
    "QueryText": f"<QueryText>{QUERY_A}</QueryText>",
    "ListSettings": "<ListSettings/>",
}

FIELD_SORT_KEY = ('<Field xsi:type="dcssch:DataSetFieldField">\n'
                  '\t<dcssch:dataPath>SortKey</dcssch:dataPath>\n'
                  '\t<dcssch:field>SortKey</dcssch:field>\n'
                  '</Field>')

FIELD_CODE = ('<Field xsi:type="dcssch:DataSetFieldField">\n'
              '\t<dcssch:dataPath>Code</dcssch:dataPath>\n'
              '\t<dcssch:field>Code</dcssch:field>\n'
              '</Field>')

CALCULATED_A = ('<CalculatedField>\n'
                '\t<dcssch:dataPath>CalcA</dcssch:dataPath>\n'
                '\t<dcssch:expression>SortKey</dcssch:expression>\n'
                '</CalculatedField>')

CALCULATED_B = ('<CalculatedField>\n'
                '\t<dcssch:dataPath>CalcA</dcssch:dataPath>\n'
                '\t<dcssch:expression>Description</dcssch:expression>\n'
                '</CalculatedField>')

PARAMETER_A = ('<Parameter>\n'
               '\t<dcssch:name>ParamA</dcssch:name>\n'
               '\t<dcssch:valueType><v8:Type>xs:string</v8:Type></dcssch:valueType>\n'
               '\t<dcssch:value xsi:nil="true"/>\n'
               '</Parameter>')

PARAMETER_TITLED = ('<Parameter>\n'
                    '\t<dcssch:name>ParamA</dcssch:name>\n'
                    '\t<dcssch:title>\n'
                    '\t\t<v8:item>\n\t\t\t<v8:lang>en</v8:lang>\n'
                    '\t\t\t<v8:content>Probe parameter</v8:content>\n\t\t</v8:item>\n'
                    '\t</dcssch:title>\n'
                    '\t<dcssch:valueType><v8:Type>xs:string</v8:Type></dcssch:valueType>\n'
                    '\t<dcssch:value xsi:nil="true"/>\n'
                    '</Parameter>')

#: A manual query that projects a key field and a second field. A key type and
#: a key field belong to a manual query without a main table, so the control of
#: those probes names neither a main table nor an automatic query.
SETTINGS_KEYED = dict(SETTINGS_MANUAL, QueryText=f"<QueryText>{QUERY_B}</QueryText>")

KEY_FIELD_REF = "<KeyField>Ref</KeyField>"

#: A control form per group of probes that must share one baseline. Every
#: feature keeps exactly one control, so its probes stay comparable.
CONTROLS = {
    # A list that names no table: the probe inserts the main table itself. The
    # platform reads a manual query and a dynamic read from every list, so the
    # control names them even where it names no table.
    "bare": dict(settings={"ManualQuery": "<ManualQuery>false</ManualQuery>",
                           "DynamicDataRead": "<DynamicDataRead>true</DynamicDataRead>",
                           "ListSettings": "<ListSettings/>"}),
    "automatic": dict(settings=SETTINGS_AUTOMATIC),
    "manual": dict(settings=SETTINGS_MANUAL),
    "fields": dict(settings=dict(SETTINGS_AUTOMATIC, Field=FIELD_SORT_KEY)),
    "calculated": dict(settings=dict(SETTINGS_AUTOMATIC, CalculatedField=CALCULATED_A)),
    "parameter": dict(settings=dict(SETTINGS_MANUAL, Parameter=PARAMETER_A)),
    "keyed": dict(settings=SETTINGS_KEYED),
    "typed": dict(settings=dict(SETTINGS_KEYED, KeyField=KEY_FIELD_REF)),
    # The form names one group, so a probe changes which group it refers to
    # instead of inserting a property the platform stores by position.
    "form": dict(settings=SETTINGS_AUTOMATIC, root=f"<GroupList>{GROUP}</GroupList>"),
}


# ---------------------------------------------------------------------------
# Probes
# ---------------------------------------------------------------------------

def _element(tag, value):
    return f"<{tag}>{value}</{tag}>"


def probes(literals):
    """Every probe of the scene, one entry per measured value."""
    out = []

    def add(feature, host, control, label, *, settings=None, table=None, root=None,
            evidence=None, alternative=None):
        out.append(dict(feature=feature, host=host, control=control, label=label,
                        settings=settings or {}, table=table or {}, root=root,
                        evidence=evidence or FEATURES[feature][2],
                        alternative=alternative))

    # --- DynamicListExtInfo: settings of the list attribute -----------------
    for value in ("true", "false"):
        for feature, tag in (
                ("DynamicListExtInfo.autoFillAvailableFields", "AutoFillAvailableFields"),
                ("DynamicListExtInfo.autoSaveUserSettings", "AutoSaveUserSettings"),
                ("DynamicListExtInfo.dynamicDataRead", "DynamicDataRead"),
                ("DynamicListExtInfo.getInvisibleFieldPresentations", "GetInvisibleFieldPresentations")):
            add(feature, ATTRIBUTE, "automatic", value, settings={tag: _element(tag, value)})

    for value in ("true", "false"):
        add("DynamicListExtInfo.customQuery", ATTRIBUTE, "manual", value,
            settings={"ManualQuery": _element("ManualQuery", value)})

    add("DynamicListExtInfo.mainTable", ATTRIBUTE, "bare", "filter",
        settings={"MainTable": f"<MainTable>Catalog.{CATALOG}</MainTable>"})
    add("DynamicListExtInfo.mainTable", ATTRIBUTE, "bare", "other",
        settings={"MainTable": f"<MainTable>Catalog.{OTHER_CATALOG}</MainTable>"})

    add("DynamicListExtInfo.queryText", ATTRIBUTE, "manual", "query2",
        settings={"QueryText": f"<QueryText>{QUERY_B}</QueryText>"})
    add("DynamicListExtInfo.queryText", ATTRIBUTE, "manual", "query3",
        settings={"QueryText": f"<QueryText>{QUERY_C}</QueryText>"})

    # One element against none, then the same element with a changed property.
    add("DynamicListExtInfo.fields", ATTRIBUTE, "fields", "removed", settings={"Field": None})
    add("DynamicListExtInfo.fields", ATTRIBUTE, "fields", "changed", settings={"Field": FIELD_CODE})
    add("DynamicListExtInfo.calculatedFields", ATTRIBUTE, "calculated", "removed",
        settings={"CalculatedField": None})
    add("DynamicListExtInfo.calculatedFields", ATTRIBUTE, "calculated", "changed",
        settings={"CalculatedField": CALCULATED_B})
    add("DynamicListExtInfo.parameters", ATTRIBUTE, "parameter", "removed",
        settings={"Parameter": None})
    add("DynamicListExtInfo.parameters", ATTRIBUTE, "parameter", "changed",
        settings={"Parameter": PARAMETER_TITLED})

    # A key field and a key type belong to a manual query without a main table,
    # so the control of these probes is a query that projects both fields.
    add("DynamicListExtInfo.keyField", ATTRIBUTE, "keyed", "description",
        settings={"KeyField": "<KeyField>Description</KeyField>"})
    add("DynamicListExtInfo.keyField", ATTRIBUTE, "keyed", "pair",
        settings={"KeyField": KEY_FIELD_REF + "\n<KeyField>Description</KeyField>"})

    for value in literals["DynamicListKeyType"]:
        add("DynamicListExtInfo.keyType", ATTRIBUTE, "typed", "enum_" + value,
            settings={"KeyType": _element("KeyType", value)})

    # --- DynamicListTableExtInfo: properties of the table -------------------
    for value in ("true", "false"):
        for feature, tag in (
                ("DynamicListTableExtInfo.allowGettingCurrentRowURL", "AllowGettingCurrentRowURL"),
                ("DynamicListTableExtInfo.allowRootChoice", "AllowRootChoice"),
                ("DynamicListTableExtInfo.autoRefresh", "AutoRefresh"),
                ("DynamicListTableExtInfo.restoreCurrentRow", "RestoreCurrentRow"),
                ("DynamicListTableExtInfo.showRoot", "ShowRoot")):
            add(feature, TABLE, "automatic", value, table={tag: _element(tag, value)})

    for value in ("2", "7"):
        add("DynamicListTableExtInfo.autoRefreshPeriod", TABLE, "automatic", value,
            table={"AutoRefreshPeriod": f"<AutoRefreshPeriod>{value}</AutoRefreshPeriod>"})

    for value in literals["FoldersAndItemsUse"]:
        add("DynamicListTableExtInfo.choiceFoldersAndItems", TABLE, "automatic", "enum_" + value,
            table={"ChoiceFoldersAndItems": _element("ChoiceFoldersAndItems", value)})

    for value, period in PERIOD_PROBES.items():
        if value not in literals["StandardPeriod"]:
            raise ValueError("the StandardPeriod domain lacks " + value)
        add("DynamicListTableExtInfo.period", TABLE, "automatic", "enum_" + value,
            table={"Period": period})

    for value in literals["UpdateOnDataChange"]:
        add("DynamicListTableExtInfo.updateOnDataChange", TABLE, "automatic", "enum_" + value,
            table={"UpdateOnDataChange": _element("UpdateOnDataChange", value)})

    # A reference value is spelled the way the repository writes one to an
    # empty catalogue item: a design-time reference, which the platform
    # resolves to the type and the value. The typed element was stored as a
    # plain string instead, so it stays as the candidate alternative.
    for label, owner, reference in (("empty", CATALOG, EMPTY_REF),
                                    ("other", OTHER_CATALOG, OTHER_REF)):
        parent = (f'<TopLevelParent xsi:type="xr:DesignTimeRef">'
                  f'Catalog.{owner}.EmptyRef</TopLevelParent>')
        add("DynamicListTableExtInfo.topLevelParent", TABLE, "automatic", label,
            table={"TopLevelParent": parent},
            alternative=(f'<TopLevelParent xsi:type="cfg:CatalogRef.{CATALOG}">'
                         f'{reference}</TopLevelParent>'))

    # Both reference properties name an item of the form. A name no item
    # declares is not a refusal: the platform stores the id it happens to
    # spell, so a dangling probe measures an element it never named.
    add("DynamicListTableExtInfo.userSettingsGroup", TABLE, "automatic", "group",
        table={"UserSettingsGroup": f"<UserSettingsGroup>{GROUP}</UserSettingsGroup>"})
    add("DynamicListTableExtInfo.userSettingsGroup", TABLE, "automatic", "other",
        table={"UserSettingsGroup": f"<UserSettingsGroup>{OTHER_GROUP}</UserSettingsGroup>"})

    # --- DynamicListFormExtInfo: the form of a dynamic list -----------------
    add("DynamicListFormExtInfo.groupList", FORM, "form", "group",
        root=f"<GroupList>{GROUP}</GroupList>")
    add("DynamicListFormExtInfo.groupList", FORM, "form", "other",
        root=f"<GroupList>{OTHER_GROUP}</GroupList>")

    return out


def _flat(text):
    """Whitespace-insensitive form: a fragment is placed with its own indent."""
    return " ".join(text.split())


def _fragment(probe, tag):
    for part in ("settings", "table"):
        if tag in probe[part]:
            return probe[part][tag] or ""
    return probe["root"] or ""


def _case(probe, plan, version):
    feature, host = probe["feature"], probe["host"]
    row = plan[feature]
    control = CONTROLS[probe["control"]]
    settings = dict(control["settings"], **probe["settings"])
    control_xml = form_xml(version, control["settings"], host, root=control.get("root", ""))
    variant_xml = form_xml(version, settings, host, probe["table"], probe["root"] or "")
    tag = row["xmlTag"]
    fragment = _fragment(probe, tag)
    if fragment and _flat(fragment) not in _flat(variant_xml):
        raise ValueError("scene probe does not carry its shape: " + feature)
    # The settings of a dynamic list are a property bag, so the record of a
    # scene is read by pair name: a probe that adds a field must not report the
    # position every later pair moved to.
    case = rest.Case(feature, host, row["modelType"], tag, probe["label"], fragment,
                     control_xml, variant_xml, evidence=probe["evidence"],
                     container="Settings" if host == ATTRIBUTE else "", bags=True)
    if probe["evidence"] != "candidate":
        return case
    if not probe["alternative"]:
        raise ValueError("candidate probe without an alternative: " + feature)
    variant = case.variant.replace(case.fragment, probe["alternative"], 1)
    if variant == case.variant:
        raise ValueError("candidate alternative does not replace its shape: " + feature)
    alternative = rest.replace(case, fragment=probe["alternative"], variant=variant, alternatives=())
    return rest.replace(case, alternatives=(alternative,))


def cases(plan, version, literals):
    """Every scene case for one XML version, in a stable order.

    The collector walks whole families of one key and host and returns its rows
    in that order, while the run pairs them with the planned cases positionally.
    A feature's probes therefore stay adjacent: the boolean loop above emits
    them interleaved, so group them again by first appearance.
    """
    out = [_case(probe, plan, version) for probe in probes(literals)]
    if len({c.name for c in out}) != len(out):
        raise ValueError("duplicate scene case")
    missing = set(FEATURES) - {c.key for c in out}
    if missing:
        raise ValueError("scene features without a probe: " + ", ".join(sorted(missing)))
    families = {}
    for case in out:
        families.setdefault((case.key, case.host), []).append(case)
    return [case for family in families.values() for case in family]


# ---------------------------------------------------------------------------
# Plan, domains and the report's path base
# ---------------------------------------------------------------------------

def plan(inventory):
    """Replace the stage 2 rows of the measured features with scene rows."""
    missing = set(FEATURES) - set(inventory)
    if missing:
        raise ValueError("unknown scene feature: " + ", ".join(sorted(missing)))
    result = dict(inventory)
    for feature, (host, tag, evidence) in FEATURES.items():
        row = inventory[feature]
        result[feature] = {k: v for k, v in row.items() if k not in ("status", "reason")}
        result[feature].update(hosts=[host], xmlTag=tag, account="scene",
                               shapeEvidence=evidence, scene=SCENE)
    return result


def declare_domains(literals):
    """Add the repository's literals for the domains the collector lacks.

    Only a domain with the exact name is reused: `FoldersAndItems` names the
    property of a catalogue attribute, not the table's `ChoiceFoldersAndItems`.
    """
    for name, (labels, source) in FALLBACK_DOMAINS.items():
        if name not in literals:
            literals.declare(name, list(labels), source)
    return literals


def path_base(scene):
    """The report's note on coordinates, naming the scene it belongs to."""
    return (f"Scene {scene}. " if scene else "") + (
        "Zero-based paths in the minimal control record. insertionPoints covers root level only. "
        "See afterInsertion for later members and nestedShift for variable nested lists.")
