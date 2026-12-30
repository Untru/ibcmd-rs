"""Remaining managed form scenes for #1622. All probes are common forms.

Element order follows ibcmd-format-schema/src/form_xml_order.rs. The root
properties follow native_root_property_bag in ibcmd-form-writer/src/lib.rs.
The scene inventory describes XML inputs, never a claim of native acceptance.
"""

import form_oracle as fo
import form_oracle_rest as rest
import form_oracle_scenes as lists
import form_oracle_extension as extension
import form_oracle_settings as settings
import form_oracle_cells as cells

SCENES = (lists.SCENE, "forms", "commands", "values", "settings", "extension", "cells", "all")
GROUPS = (lists.GROUP, lists.OTHER_GROUP)
FOLDERS = "useForFoldersAndItems"
EXCLUDED = "FormStandardCommandSource.excludedCommands"
APPLICATION = "ReportFormExtInfo.viewModeApplicationOnSetReportResult"
GEO = "GeographicalMapFieldExtInfo."
INTERFACE = "FormCommandInterfaceItem."

# Declaration, XML element and any intermediate children. A panel item has no
# independent name/id. Its containing form has exactly one such item.
FORMS = {
    "CatalogFormExtInfo." + FOLDERS: ("CatalogForm", "UseForFoldersAndItems"),
    "ChartOfCharacteristicTypesFormExtInfo." + FOLDERS:
        ("ChartOfCharacteristicTypesForm", "UseForFoldersAndItems"),
    "DocumentFormExtInfo.autoTime": ("DocumentForm", "AutoTime"),
    "DocumentFormExtInfo.usePostingMode": ("DocumentForm", "UsePostingMode"),
    "DocumentFormExtInfo.repostOnWrite": ("DocumentForm", "RepostOnWrite"),
    "ReportFormExtInfo.reportResult": ("ReportForm", "ReportResult"),
    "ReportFormExtInfo.detailsInformation": ("ReportForm", "DetailsData"),
    "ReportFormExtInfo.settingsForm": ("ReportForm", "ReportFormType"),
    "ReportFormExtInfo.currentVariantPresentationField": ("ReportForm", "VariantAppearance"),
    "ReportFormExtInfo.showState": ("ReportForm", "AutoShowState"),
    "ReportFormExtInfo.userSettingsGroup": ("ReportForm", "CustomSettingsFolder"),
    "ReportFormExtInfo.reportResultViewMode": ("ReportForm", "ReportResultViewMode"),
    APPLICATION: ("ReportForm", "ViewModeApplicationOnSetReportResult"),
    "SettingsComposerFormExtInfo.userSettingsGroup": ("SettingsComposerForm", "CustomSettingsFolder"),
    "Form.settingsStorage": ("Form", "SettingsStorage"),
}

PANEL = "CommandInterface/NavigationPanel"
COMMANDS = {
    "Form.commandInterface": ("CommandInterfaceForm", "CommandInterface"),
    "FormCommandInterface.navigationPanel": ("CommandInterfaceForm", "NavigationPanel", "CommandInterface"),
    "FormCommandInterface.commandBar": ("CommandInterfaceForm", "CommandBar", "CommandInterface"),
    "FormCommandInterfaceItems.cmiFragmentRecord": ("CommandInterfaceForm", "Item", PANEL),
    INTERFACE + "command": ("CommandInterfaceForm", "Command", PANEL + "/Item"),
    INTERFACE + "type": ("CommandInterfaceForm", "Type", PANEL + "/Item"),
    INTERFACE + "commandParameter": ("CommandInterfaceForm", "Attribute", PANEL + "/Item"),
    INTERFACE + "group": ("CommandInterfaceForm", "CommandGroup", PANEL + "/Item"),
    INTERFACE + "index": ("CommandInterfaceForm", "Index", PANEL + "/Item"),
    INTERFACE + "userVisible": ("CommandInterfaceForm", "Visible", PANEL + "/Item"),
    "ButtonGroupExtInfo.commandSource": ("ButtonGroup", "CommandSource"),
    "CommandBarExtInfo.commandSource": ("CommandBar", "CommandSource"),
    "PopupGroupExtInfo.commandSource": ("Popup", "CommandSource"),
    EXCLUDED: (("Form", "Table"), "ExcludedCommand", "CommandSet"),
}

MOBILE = "MobileDeviceCommandBarContent"
ITEM_CONTAINERS = {"InputField": "ChoiceList/Item", "MobileCommandBarForm": MOBILE + "/Item"}
VALUES = {
    "ValueListExtInfo.itemValueType": ("ValueListAttribute", "Settings"),
    "Form.mobileDeviceCommandBarContent": ("MobileCommandBarForm", MOBILE),
    "ValueListItem.value": ("MobileCommandBarForm", "Value", MOBILE + "/Item"),
    "InputFieldExtInfo.choiceForm": ("InputField", "ChoiceForm"),
    "AccountTypeValue.value": ("InputField", "Value", "ChoiceList/Item/Value"),
    "Form.conditionalAppearance": ("ConditionalAppearanceForm", "ConditionalAppearance", "Attributes"),
    GEO + "borderColor": ("GeographicalSchemaField", "BorderColor"),
    GEO + "output": ("GeographicalSchemaField", "Output"),
    # Try the potentially hanging localized presentation last on each host.
    "ValueListItem.checkState": (tuple(ITEM_CONTAINERS), "CheckState", ITEM_CONTAINERS),
    "ValueListItem.presentation": (tuple(ITEM_CONTAINERS), "Presentation", ITEM_CONTAINERS),
}

FEATURES = {"forms": FORMS, "commands": COMMANDS, "values": VALUES}

ROOT_SHIFT = " Root positions are for this control and shift with bag size and child count."
PLACES = {
    extension.BASE: dict(place={"AdoptedForm": ["[9]"]},
                         note="Whole BaseForm after flag [8]. form_extension.rs adopted_base_record_slot "
                              "returns trailing[6]. Only the snapshot Width varies."),
    "Form.commandInterface": dict(place={"CommandInterfaceForm": ["[6]", "[7]"]},
                                  note="Navigation panel and command bar. This probe fills only the panel."),
    "FormCommandInterface.navigationPanel": dict(place={"CommandInterfaceForm": ["[6]"]},
                                                 note="Navigation panel with its items."),
    "FormCommandInterface.commandBar": dict(place={"CommandInterfaceForm": ["[7]"]},
                                            note="Command bar with its items."),
    "FormCommandInterfaceItems.cmiFragmentRecord": dict(place={"CommandInterfaceForm": ["[6][2]"]},
                                                       note="First item record in the navigation panel."),
    INTERFACE + "command": dict(place={"CommandInterfaceForm": ["[6][2][2]"]},
                                note="Command id and UUID pair in the first panel item."),
    EXCLUDED: dict(place={"Form": ["[32]"], "Table": ["[60]"]},
                   note="Entire list of excluded commands." + ROOT_SHIFT),
    "Form.mobileDeviceCommandBarContent": dict(place={"MobileCommandBarForm": ["[52]"]},
                                               note="Ordered list of mobile bar items." + ROOT_SHIFT),
    "ValueListItem.value": dict(place={"MobileCommandBarForm": ["[52][3]"]},
                                note="Typed value of the first mobile bar item." + ROOT_SHIFT),
    GEO + "borderColor": dict(place={"GeographicalSchemaField": ["[39][7]"]},
                              note="Complete border colour record."),
    "Form.conditionalAppearance": dict(place={"ConditionalAppearanceForm": ["[3][4]"]}, regionStart=True,
                                       note="Conditional appearance is a range, from this member (its count) to the end of "
                                            "[3], after the attributes. The container values show the range in added braces."),
}
PLACES.update(settings.PLACES)
PLACES.update(cells.PLACES)


def with_places(inventory):
    """Supply declarations for archived scenes without replacing their probe definitions."""
    result = dict(inventory)
    for key, declaration in PLACES.items():
        row = inventory.get(key, {})
        if row.get("account") == "scene":
            result[key] = dict(row, **declaration)
    return result


# Only Auto is witnessed for application mode, and mobile items in the
# writer's census always have an empty presentation and check state zero.
CANDIDATES = {APPLICATION, "ValueListItem.presentation", "ValueListItem.checkState",
              GEO + "borderColor", GEO + "output"}

COMMON = "Common.xcore: crates/ibcmd-edt/vendor/morph1c/inventory/enums.jsonl"
DOMAINS = {
    "FoldersAndItemsUse": lists.FALLBACK_DOMAINS["FoldersAndItemsUse"],
    "AutoTimeMode": (["CurrentOrLast", "DontUse", "Last", "First", "CurrentOrFirst"], COMMON),
    "PostingModeUse": (["Auto", "Regular", "RealTime", "Ask"], COMMON),
    "AutoShowStateMode": (["Auto", "DontShow", "Show", "ShowOnComposition"], COMMON),
    "ReportResultViewMode": (["Auto", "Default", "Compact"], COMMON),
    "ReportFormType": (["Main", "Settings", "Variant"], "form-schema: REPORT_FORM_TYPE_VALUES"),
    "ViewModeApplicationOnSetReportResult": (["Auto", "Apply", "DontApply"],
                                             "candidate: EDT 2026.2.2 Form.xcore"),
    "CommandKind": (["Auto", "Added"], "form-writer: native_command_interface_item"),
    "AccountType": (["Active", "Passive", "ActivePassive"], COMMON),
}
SCENE_DOMAINS = {"forms": ("FoldersAndItemsUse", "AutoTimeMode", "PostingModeUse",
                           "AutoShowStateMode", "ReportResultViewMode", "ReportFormType",
                           "ViewModeApplicationOnSetReportResult"),
                 "commands": ("CommandKind",), "values": ("AccountType",)}


def declare_domains(literals, scene):
    if scene == "extension":
        literals.declare("ExtendedMethodCallType", extension.CALL_TYPES, extension.SOURCE)
    if scene in (lists.SCENE, "all"):
        lists.declare_domains(literals)
    for name, domains in SCENE_DOMAINS.items():
        if scene in (name, "all"):
            for kind in domains:
                if kind not in literals:
                    labels, source = DOMAINS[kind]
                    literals.declare(kind, list(labels), source)
    return literals


# Form.xcore holders do not have independent XML values. Name concrete
# members so that a reader can follow the measurements of the contents.
HOLDERS = {
    "Form": "DocumentFormExtInfo.autoTime and ReportFormExtInfo.reportResult",
    "FormAttribute": "DynamicListExtInfo.mainTable and ValueListExtInfo.itemValueType",
    "Table": "DynamicListTableExtInfo.autoRefresh and userSettingsGroup",
    "FormField": "InputFieldExtInfo.choiceForm and GeographicalMapFieldExtInfo.output",
    "FormGroup": "CommandBarExtInfo.commandSource and PopupGroupExtInfo.commandSource",
    "Decoration": "PictureDecorationExtInfo.picture and pictureSize",
    "Addition": "SearchStringAdditionExtInfo.width and autoMaxWidth",
}
EXTENSIONS = {"CommandHandlerExtension", "EventHandlerExtension",
              "FormExtensionCommandHandlerContainer", "ExtensionUserChangedPropertyEntry"}

#: The three verdicts for a property without a measured XML value. `not_stored`
#: has no place for the property's own value in the body (a holder may keep its
#: members in their own cells); `derived` is computed by the platform from other
#: data and XML cannot set it (a place may be published); `no_xml` is ignored
#: by the import and never written by the export.
VERDICTS = ("not_stored", "derived", "no_xml")

#: Every account the plan may publish. An account outside this set is an error.
KNOWN_ACCOUNTS = {"supplement", "phase0", "transient", "not_probed", "stage1", "scene", *VERDICTS}

#: The four features whose type is the name of the host element.
ELEMENT_TYPES = {cls + ".type" for cls in ("Addition", "Decoration", "FormField", "FormGroup")}

#: Rows the extension scene declares. The combined plan leaves them without a
#: verdict until the extension results are merged.
EXTENSION_ROWS = set(extension.FEATURES) | {
    "ExtensionUserChangedPropertyEntry.key", "ExtensionUserChangedPropertyEntry.value"}

#: Features stage 1 probed without a result. Their verdict is published in the
#: scenes report; the stage 1 files stay untouched.
STAGE1_UNRESOLVED = {"Form.interfaceType", "FormAttribute.comment", "FormCommand.comment",
                     "FormParameter.comment", "Table.complexSettingsViewMode"}

#: A verdict that differs by build family: 8.3.27.2214 never exports the tag,
#: 8.5.1.1621 and 8.5.4.2145 derive it.
BUILD_VERDICTS = {
    "Table.complexSettingsViewMode": {
        "8.3": ("not_stored", "The tag leaves the body and the export the same; 8.3.27.2214 never exports it."),
        "8.5": ("derived", "8.5.1.1621 and 8.5.4.2145 export Show for a table on Composer.UserSettings and for "
                           "no other path; Show, DontShow and a nonsense XML value give the same body. No "
                           "successfully tested cell of the table and attribute records changes it, and the "
                           "slot search found no place (8.5.4). DontShow set in Designer is untested."),
    },
}

#: Places of derived rows, in the format the measured rows use.
PLACE_VERDICTS = {
    "FormItem.origin": {"place": {"FormItem": ["[2]"]}},
}


def disposition(key):
    cls, prop = key.split(".")
    if cls == "FormStandardCommand":
        return "not_stored", (
            "The form keeps an excluded standard command as a bare GUID. An attribute on ExcludedCommand is "
            "refused; a neighbouring Command element with properties leaves the body the same (8.3.27, 8.5.1, 8.5.4). Tried "
            "for userVisible, text, shortcut, representation and defaultCommand; the other nine follow from "
            "the record being one GUID.")
    if key == "FormStandardCommandSource.commands":
        return "not_stored", "The record holds only the count and the GUIDs of the excluded commands (8.3.27, 8.5.1, 8.5.4)."
    if cls == "DataPathReferredObject" or key in ("AbstractDataPath.objects", "AbstractDataPath.extraPaths"):
        return "not_stored", (
            "The body keeps a data path as a list of member ids and XML as one text; neither has a place for "
            "resolved objects or extra paths (8.3.27, 8.5.1, 8.5.4).")
    if cls == "MultiLanguageDataPath":
        return "not_stored", (
            "The body has one path per item; EDT exports only the active path. The class is obsolete: EDT "
            "replaced it with an ordinary data path in 2021.3 (press report, not measured). A real "
            "multi-language attribute was not tested.")
    if key == "Form.commandPanelGlobalCommandSource":
        return "not_stored", (
            "The reference is stored on the item as CommandSource FormCommandPanelGlobalCommands; no cell of "
            "the form record answers with a tag of this property (8.3.27, 8.5.4).")
    if key == "Form.extensionForm":
        return "not_stored", "Back reference: the BaseForm record stays the same when the extension form changes (8.3.27, 8.5.1, 8.5.4)."
    if prop == "extInfo" and cls in HOLDERS:
        return "not_stored", ("No value of its own in the body: the holder has no independent XML value, and "
                              "form_xml_order writes its members into the item's own cells, including "
                              + HOLDERS[cls] + ".")
    if cls == "ExtensionAdoptedProperty" or key == "FormVisualEntity.userChangedProperties":
        return "not_stored", (
            "Changing the title, ReadOnly, Visible or an event of an adopted item changes only the cells of "
            "the changed properties; the platform compares with BaseForm (8.3.27, 8.5.1, 8.5.4).")
    if key == "FormItem.positionChanged":
        return "not_stored", "Moving an adopted item changes only the order of the records (8.3.27, 8.5.1, 8.5.4)."
    if key == "FormItem.origin":
        return "derived", (
            "3 for an item that BaseForm has, 0 for the extension's own item; generated 8.5 panels carry 1. "
            "Written at import, no tag. The name origin is inferred (8.3.27, 8.5.1, 8.5.4).")
    if key == "Group.degeneratable":
        return "not_stored", (
            "No tested cell of seven kinds of groups answers with the tag (8.3.27, 8.5.4); no such tag in 65 470 "
            "usual groups of a real configuration. Only the usual group was walked in full, and some cells "
            "refuse every tried value.")
    if key in ("CommandBarHolder.topCommandBar", "CommandBarHolder.bottomCommandBar",
               "CommandBarHolder.fABCommandBar"):
        return "no_xml", (
            "The tags leave the body and the export the same (8.3.27, 8.5.1, 8.5.4). On 8.5.4 six optional, "
            "template-relative places of the form record ([28], [33], [34], [52], [53], [59]) accept a panel "
            "record of kind 12, 13 or 14 and the export stays the same; which place belongs to which bar is "
            "not known. All six are 0 in a form made from XML; in 16 581 real 8.3 forms [28], [33] and [34] "
            "are 0.")
    if key == "Form.interfaceType":
        return "not_stored", (
            "The tag leaves the body the same (8.3.27.2214, 8.5.1.1664, 8.5.4.2145). 8.5.1.1664 and 8.5.4.2145 "
            "give the same body in four interface compatibility modes; 8.3.27.2214 ran Taxi only. No cell of "
            "the form record answers with the tag (8.3.27.2214, 8.5.4.2145).")
    if key in ("FormAttribute.comment", "FormCommand.comment", "FormParameter.comment"):
        return "not_stored", (
            "The tag leaves the body the same (8.3.27.2214, 8.5.1.1664, 8.5.4.2145). In 213 956 attribute, "
            "parameter and command records of a real configuration made in Designer every string cell belongs "
            "to a known property, so no cell holds a comment; whether a comment was ever entered is not known, "
            "and the absence of storage is inferred (8.3 records; the 8.5 command record adds two numbers, no "
            "string).")
    if key == "Table.complexSettingsViewMode":
        return "derived", BUILD_VERDICTS["Table.complexSettingsViewMode"]["8.5"][1]
    if cls in EXTENSIONS or key == "Form.baseForm":
        return "not_probed", "Extension forms require a separate .cfe configuration and base form."
    if key.startswith(GEO) and prop in ("autoMaxHeight", "autoMaxWidth", "height", "horizontalStretch",
                                        "maxHeight", "maxWidth", "minWidth", "verticalStretch", "width"):
        return "stage1", "Measured on GeographicalSchemaField in all three form-oracle-rest reference files."
    raise ValueError("unaccounted stage 2 feature: " + key)


def checked(result):
    """Refuse an account the plan does not know how to publish."""
    for key, row in result.items():
        accounts = [row.get("account")]
        accounts += [verdict.get("account") for verdict in row.get("verdicts", {}).values()]
        for account in accounts:
            if account not in KNOWN_ACCOUNTS:
                raise ValueError("unknown account for feature %s: %r" % (key, account))
    return result


def plan(inventory, scene):
    if scene not in SCENES:
        raise ValueError("unknown scene: " + scene)
    if scene == "extension":
        return checked(with_places({**inventory, **extension.declarations(inventory)}))
    if scene == "settings":
        return checked(with_places({**inventory, **settings.declarations(inventory)}))
    if scene == "cells":
        return checked(with_places({**inventory, **cells.declarations(inventory)}))
    result = lists.plan(inventory) if scene in (lists.SCENE, "all") else dict(inventory)
    if scene == lists.SCENE:
        return checked(result)
    for name, features in FEATURES.items():
        if scene not in (name, "all"):
            continue
        for key, (host, tag, *path) in features.items():
            row = dict(inventory[key])
            del row["status"], row["reason"]
            row.update(account="scene", scene=name, xmlTag=tag,
                       hosts=[host] if isinstance(host, str) else list(host),
                       shapeEvidence="candidate" if key in CANDIDATES else "repository")
            if path:
                row["container"], = path
            result[key] = row
    if scene == "all":
        result.update(settings.declarations(result))
        result.update(cells.declarations(result))
    scene_features = set(lists.FEATURES)
    scene_features.update(settings.FEATURES, cells.FEATURES, cells.HOLDERS)
    for features in FEATURES.values():
        scene_features.update(features)
    for key, row in result.items():
        if key in scene_features:
            continue
        # Only the combined plan replaces the rows stage 1 left without an
        # account. A single-scene plan keeps the rows it published before.
        stage_two = row.get("reason") == "stage 2"
        if stage_two or (scene == "all" and (row.get("account") == "transient"
                                             or key in STAGE1_UNRESOLVED)):
            status, reason = disposition(key)
            if status == "stage1":
                result[key] = dict(row, account=status, status="measured", reason=reason,
                                   measuredHost="GeographicalSchemaField")
            else:
                result[key] = dict(row, account=status, status=status, reason=reason,
                                   **PLACE_VERDICTS.get(key, {}))
                if key in BUILD_VERDICTS:
                    result[key]["verdicts"] = {
                        family: dict(account=account, status=account, reason=text)
                        for family, (account, text) in BUILD_VERDICTS[key].items()}
    return checked(with_places(result))


def run_cells(session, directory, plan, info, args):
    """The cells collector: the scene owns its forms and its .cf patch."""
    return cells.run(session, directory, plan, info, args)


def path_base(scene):
    note = lists.path_base(scene)
    if scene == "extension":
        note += " Adopted forms use the full .cfe form envelope."
    if scene in ("commands", "values", "all"):
        note += " CommandInterfaceForm and ConditionalAppearanceForm use the full form envelope."
    if scene in ("settings", "all"):
        note += (" Paths of a button, an addition and an attribute are inside the record of that"
                 " host; a document-typed attribute and a dynamic list are attribute records.")
    if scene in ("cells", "all"):
        note += (" A cell probe rewrites one cell of a stored form body inside a saved .cf and"
                 " reads the export: its record cites the cell path, not a supplied element.")
    return note


# Metadata follows tests/fixtures/eds-matrix/Documents and native-evidence
# chart-of-characteristic-types and dcs-form-list-settings-server-state.
# SettingsStorage has just the Manager type (format-schema/settings_storage).
CHART = "ChartOfCharacteristicTypes"
OWNED = "OwnedProbe"
CHOICE = "ChoiceCatalog"
CHOICE_FORMS = ("SelectA", "SelectB")
STORES = ("StoreA", "StoreB")
OBJECT_TYPES = ("Object", "Ref", "Selection", "List", "Manager")
DOCUMENT_PROPERTIES = (
    "<UseStandardCommands>true</UseStandardCommands><Numerator/>"
    "<NumberType>String</NumberType><NumberLength>9</NumberLength>"
    "<NumberAllowedLength>Variable</NumberAllowedLength><NumberPeriodicity>Nonperiodical</NumberPeriodicity>"
    "<CheckUnique>true</CheckUnique><Autonumbering>true</Autonumbering>"
    "<Posting>Allow</Posting><RealTimePosting>Allow</RealTimePosting>"
    "<RegisterRecordsDeletion>AutoDeleteOnUnpost</RegisterRecordsDeletion>"
    "<RegisterRecordsWritingOnPost>WriteSelected</RegisterRecordsWritingOnPost>"
    "<SequenceFilling>AutoFill</SequenceFilling><RegisterRecords/>")
CHART_PROPERTIES = (
    "<UseStandardCommands>true</UseStandardCommands><IncludeHelpInContents>false</IncludeHelpInContents>"
    "<CharacteristicExtValues/><Type><v8:Type>xs:string</v8:Type><v8:StringQualifiers>"
    "<v8:Length>100</v8:Length><v8:AllowedLength>Variable</v8:AllowedLength></v8:StringQualifiers></Type>"
    "<Hierarchical>true</Hierarchical><FoldersOnTop>true</FoldersOnTop><CodeLength>9</CodeLength>"
    "<CodeAllowedLength>Variable</CodeAllowedLength><DescriptionLength>25</DescriptionLength>"
    "<CodeSeries>WholeCharacteristicKind</CodeSeries><CheckUnique>false</CheckUnique>"
    "<Autonumbering>true</Autonumbering><DefaultPresentation>AsDescription</DefaultPresentation>")
CHOICE_PROPERTIES = (
    '<FormType>Managed</FormType><IncludeHelpInContents>false</IncludeHelpInContents>'
    '<UsePurposes><v8:Value xsi:type="app:ApplicationUsePurpose">PlatformApplication</v8:Value>'
    '</UsePurposes>')


def object_xml(version, kind, name, categories, properties):
    generated = ""
    for category in categories:
        prefix = category if category == "Characteristic" else kind + category
        key = name + "/" + category
        generated += (
            f'<xr:GeneratedType name="{prefix}.{name}" category="{category}">'
            f'<xr:TypeId>{lists._uuid(key + "/type")}</xr:TypeId>'
            f'<xr:ValueId>{lists._uuid(key + "/value")}</xr:ValueId></xr:GeneratedType>')
    internal = f"<InternalInfo>{generated}</InternalInfo>" if generated else ""
    # Every object with members declares them, also when it has none.
    children = "" if kind == "Form" else "<ChildObjects/>"
    return (
        f'<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="{version}" '
        'xmlns:app="http://v8.1c.ru/8.2/managed-application/core" '
        'xmlns:v8="http://v8.1c.ru/8.1/data/core" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" '
        'xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance">'
        f'<{kind} uuid="{lists._uuid(name)}">{internal}<Properties><Name>{name}</Name>'
        f'<Synonym/><Comment/>{properties}</Properties>{children}</{kind}></MetaDataObject>')


def write_metadata(src_dir, version, scene):
    if scene == lists.SCENE:
        return lists.write_metadata(src_dir, version)
    if scene == "cells":
        return  # its forms name no metadata object
    files, refs = {}, []

    def add(kind, name, xml):
        folder = "ChartsOfCharacteristicTypes" if kind == CHART else kind + "s"
        files[f"{folder}/{name}.xml"] = xml
        refs.append(f"<{kind}>{name}</{kind}>")

    if scene in ("forms", "commands", "all"):
        add("Catalog", lists.CATALOG, lists.catalog_xml(version, lists.CATALOG))
        add("Document", "PostingProbe",
            object_xml(version, "Document", "PostingProbe", OBJECT_TYPES, DOCUMENT_PROPERTIES))
    if scene in ("commands", "all"):
        owners = f'<Owners><xr:Item xsi:type="xr:MDObjectRef">Catalog.{lists.CATALOG}</xr:Item></Owners>'
        add("Catalog", OWNED, lists.catalog_xml(version, OWNED).replace("<Owners/>", owners))
    if scene == "all":
        add("Catalog", lists.OTHER_CATALOG, lists.catalog_xml(version, lists.OTHER_CATALOG))
    if scene in ("forms", "all"):
        categories = (*OBJECT_TYPES[:-1], "Characteristic", "Manager")
        add(CHART, "Traits", object_xml(version, CHART, "Traits", categories, CHART_PROPERTIES))
        add("Report", "SummaryProbe", object_xml(
            version, "Report", "SummaryProbe", ("Object", "Manager"),
            "<UseStandardCommands>true</UseStandardCommands><DefaultForm/><AuxiliaryForm/>"
            "<MainDataCompositionSchema/><DefaultSettingsForm/><AuxiliarySettingsForm/>"
            "<DefaultVariantForm/><VariantsStorage/><SettingsStorage/>"))
        for store in STORES:
            add("SettingsStorage", store, object_xml(
                version, "SettingsStorage", store, ("Manager",),
                "<DefaultSaveForm/><DefaultLoadForm/><AuxiliarySaveForm/><AuxiliaryLoadForm/>"))
    if scene in ("values", "all"):
        forms = "".join(f"<Form>{name}</Form>" for name in CHOICE_FORMS)
        add("Catalog", CHOICE, lists.catalog_xml(version, CHOICE).replace(
            "</ChildObjects>", forms + "</ChildObjects>"))
        for name in CHOICE_FORMS:
            path = f"Catalogs/{CHOICE}/Forms/{name}"
            files[path + ".xml"] = object_xml(version, "Form", name, (), CHOICE_PROPERTIES)
            files[path + "/Ext/Form.xml"] = choice_list_form(version)
    if scene in ("settings", "all"):
        # The one catalogue a reference and a list can name. The other
        # configuration scenes already declare it, so add it once.
        for kind, name, xml in settings.metadata(version):
            if f"<{kind}>{name}</{kind}>" not in refs:
                add(kind, name, xml)

    config = src_dir / "Configuration.xml"
    xml = config.read_text(encoding="utf-8-sig")
    if (not refs or xml.count("<ChildObjects>") != 1 or xml.count("</ChildObjects>") != 1
            or any(ref in xml for ref in refs)
            or any((src_dir / path).exists() for path in files)):
        raise ValueError("unexpected probe configuration")
    for name, text in files.items():
        path = src_dir / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8-sig")
    config.write_text(xml.replace("</ChildObjects>", "".join(refs) + "</ChildObjects>"),
                      encoding="utf-8-sig")


def choice_list_form(version):
    settings = dict(lists.SETTINGS_AUTOMATIC, MainTable=f"<MainTable>Catalog.{CHOICE}</MainTable>")
    return lists.form_xml(version, settings, lists.TABLE)


# A single hole in each complete form keeps every sibling fixed across a family.
HOLE = "<ProbeProperty/>"


def element(tag, text):
    return f"<{tag}>{text}</{tag}>"


def main_attribute(kind):
    return rest.attr("Source", 1, kind).replace(
        "</Attribute>", "<MainAttribute>true</MainAttribute></Attribute>")


MAIN_TYPES = {
    "CatalogForm": "cfg:CatalogObject." + lists.CATALOG,
    "ChartOfCharacteristicTypesForm": "cfg:ChartOfCharacteristicTypesObject.Traits",
    "DocumentForm": "cfg:DocumentObject.PostingProbe",
    "ReportForm": "cfg:ReportObject.SummaryProbe",
    "SettingsComposerForm": "dcsset:SettingsComposer",
}
REFERENCES = {
    "ReportResult": ("SheetA", "SheetB"),
    "DetailsData": ("DetailsA", "DetailsB"),
    "VariantAppearance": ("CaptionA", "CaptionB"),
    "CustomSettingsFolder": GROUPS,
    "SettingsStorage": tuple("SettingsStorage." + s for s in STORES),
}
DEFAULTS = {
    "AutoTime": "CurrentOrLast", "UsePostingMode": "Auto", "RepostOnWrite": "true",
    "ReportFormType": "Main", "AutoShowState": "Auto", "ReportResultViewMode": "Auto",
    "ViewModeApplicationOnSetReportResult": "Auto",
}


def root_form(version, host, tag):
    attrs = main_attribute(MAIN_TYPES[host]) if host in MAIN_TYPES else ""
    items = ""
    if host in ("ReportForm", "SettingsComposerForm"):
        items = "".join(lists.GROUP_ITEMS)
    if host == "ReportForm":
        for i, (field, kind) in enumerate((("ReportResult", "mxl:SpreadsheetDocument"),
                                           ("DetailsData", "xs:string"),
                                           ("VariantAppearance", "xs:string"))):
            for j, name in enumerate(REFERENCES[field]):
                attrs += rest.attr(name, 2 + i * 2 + j, kind)
    props = HOLE
    if host in ("DocumentForm", "ReportForm"):
        props = "".join(HOLE if field == tag else element(field, DEFAULTS[field])
                        for owner, field in FORMS.values() if owner == host
                        and (field == tag or field in DEFAULTS))
    xml = fo.wrap_form_xml(version, props, items, attrs)
    if host == "ReportForm":
        xml = xml.replace("<Form ", '<Form xmlns:mxl="http://v8.1c.ru/8.2/data/spreadsheet" ', 1)
    return xml


def root_cases(version, row, emit, literals):
    host, = row["hosts"]
    tag, kind = row["xmlTag"], row["modelType"]
    template = root_form(version, host, tag)
    if tag in REFERENCES:
        values = REFERENCES[tag]
    elif kind == "boolean":
        values = ("true", "false")
    else:
        values = literals[kind]
    for value in values:
        label = "enum_" + value if kind in literals else value
        alternative = None
        if kind == "ViewModeApplicationOnSetReportResult":
            alternative = f'<{tag} xsi:type="lf:{kind}">{value}</{tag}>'
        emit(host, template, label, element(tag, value), alternative=alternative)


# native_command_interface_item, native_command_interface_command and
# format-schema/form_commands.rs. The command parameter is a data path.
COMMAND_NAMES = ("Form.Command.DoA", "Form.Command.DoB")
NAV_GROUPS = ("FormNavigationPanelGoTo", "FormNavigationPanelSeeAlso")


def interface_form(version, tag):
    attrs = "".join(rest.attr("Ref" + suffix, i, "cfg:CatalogRef." + lists.CATALOG)
                    for i, suffix in enumerate("AB", 1))
    commands = "".join(f'<Command name="Do{x}" id="{i}"><Action>Handle{x}</Action></Command>'
                       for i, x in enumerate("ABC", 1))
    if tag == "CommandInterface":
        tail = HOLE
    elif tag in ("NavigationPanel", "CommandBar"):
        tail = element("CommandInterface", HOLE)
    else:
        item = HOLE
        if tag != "Item":
            parts = dict(Command="Form.Command.DoC", Type="Added", Attribute=None,
                         CommandGroup=None, Index=None, DefaultVisible=None, Visible=None)
            if tag == "Attribute":
                parts["Command"] = f"Catalog.{OWNED}.StandardCommand.OpenByValue"
            if tag == "Visible":
                parts["DefaultVisible"] = "false"
            item = element("Item", "".join(HOLE if k == tag else element(k, value)
                                           for k, value in parts.items() if k == tag or value))
        tail = element("CommandInterface", element("NavigationPanel", item))
    return fo.wrap_form_xml(version, attributes=attrs, commands=commands, extra_tail=tail)


def command_cases(version, row, emit, literals):
    tag = row["xmlTag"]
    if tag == "ExcludedCommand":
        commands = element("CommandSet", HOLE)
        doc = fo.wrap_form_xml(version, root_props=commands,
                               attributes=main_attribute(MAIN_TYPES["DocumentForm"]))
        # Both selection commands belong to the table itself on a flat
        # collection with the default selection mode (form_body.rs).
        rows = ('<Attribute name="Rows" id="41"><Type><v8:Type>v8:ValueTable</v8:Type></Type>'
                '<Columns><Column name="Cell" id="42"><Type><v8:Type>xs:string</v8:Type>'
                '</Type></Column></Columns></Attribute>')
        item = ('<Table name="ProbeTarget" id="1"><DataPath>Rows</DataPath>' + commands
                + "".join(lists._additions("ProbeTarget")) + '</Table>')
        table = fo.wrap_form_xml(version, child_items=item, attributes=rows)
        # Keep the container on export even when the writer drops empty sets.
        for host, template, baseline, names in (
                ("Form", doc, "SetDeletionMark", ("Post", "UndoPosting")),
                ("Table", table, "Add", ("SelectAll", "ShowMultipleSelection"))):
            for name in names:
                emit(host, template, name, element(tag, name), control=element(tag, baseline))
        return
    host, = row["hosts"]
    if tag == "CommandSource":
        template = rest.render("", host, version, tag, "", HOLE)
        for source in ("Form", "FormCommandPanelGlobalCommands"):
            emit(host, template, source, element(tag, source))
        return
    template = interface_form(version, tag)
    if tag in ("CommandInterface", "NavigationPanel", "CommandBar", "Item"):
        for command in COMMAND_NAMES:
            fragment = element("Item", element("Command", command) + "<Type>Added</Type>")
            if tag != "Item":
                fragment = element("CommandBar" if tag == "CommandBar" else "NavigationPanel", fragment)
            if tag == "CommandInterface":
                fragment = element(tag, fragment)
            # Keep one complete item in controls of nested probes. An empty
            # panel disappears on export, taking the XML locator with it.
            control = "" if tag == "CommandInterface" else fragment.replace(command, "Form.Command.DoC")
            emit(host, template, command, fragment, control=control)
        return
    options = {"Command": COMMAND_NAMES, "Type": literals["CommandKind"],
               "Attribute": ("RefA", "RefB"), "CommandGroup": NAV_GROUPS,
               "Index": ("2", "7"), "Visible": ("true", "false")}
    for value in options[tag]:
        label = "enum_" + value if tag == "Type" else value
        text = element("xr:Common", value) if tag == "Visible" else value
        control = element("Command", "Form.Command.DoC") if tag == "Command" else ""
        if tag == "Type":
            control = element(tag, {"Added": "Auto", "Auto": "Added"}[value])
        emit(host, template, label, element(tag, text), control=control)


# The root trailer stores item ids. The spelling, including the namespace
# of the three children, follows format_form_mobile_device_command_bar_content_xml.
BUTTONS = ("CloseA", "CloseB")


def mobile_item(tag="", name="CloseControl"):
    fields = {"Presentation": "<xr:Presentation/>", "CheckState": "<xr:CheckState>0</xr:CheckState>",
              "Value": f'<xr:Value xsi:type="xs:string">{name}</xr:Value>'}
    return element("xr:Item", "".join(HOLE if field == tag else xml for field, xml in fields.items()))


def mobile_cases(version, host, tag, emit):
    items = "".join(f'<Button name="{name}" id="{i}"><Type>UsualButton</Type>'
                    '<CommandName>Form.StandardCommand.Close</CommandName>'
                    f'<ExtendedTooltip name="{name}Tip" id="{i + 3}"/></Button>'
                    for i, name in enumerate((*BUTTONS, "CloseControl"), 1))
    root = HOLE if tag == MOBILE else element(MOBILE, mobile_item(tag))
    template = fo.wrap_form_xml(version, root, items)
    if tag == MOBILE:
        for name in BUTTONS:
            emit(host, template, name, element(tag, mobile_item(name=name)))
    elif tag == "Value":
        for name in BUTTONS:
            emit(host, template, name, f'<xr:Value xsi:type="xs:string">{name}</xr:Value>',
                 control='<xr:Value xsi:type="xs:string">CloseControl</xr:Value>')
    else:
        item_cases(host, template, tag, emit)


def item_cases(host, template, tag, emit):
    if tag == "Presentation":
        for title in ("First", "Second"):
            emit(host, template, title, element("xr:Presentation", title),
                 control="<xr:Presentation/>", alternative=element("xr:Presentation", rest.localized(title)))
    else:
        for state in ("1", "2"):
            emit(host, template, state, element("xr:CheckState", state),
                 control="<xr:CheckState>0</xr:CheckState>",
                 alternative=f'<xr:CheckState xsi:type="xs:int">{state}</xr:CheckState>')


def appearance(value):
    # native-evidence/.../dcs-form-list-settings-server-state/.../ListForm/Ext/Form.xml
    field = lists.LIST_SOURCE + ".SortKey"
    return (
        '<ConditionalAppearance><dcsset:item><dcsset:selection><dcsset:item>'
        f'<dcsset:field>{field}</dcsset:field></dcsset:item></dcsset:selection>'
        '<dcsset:filter><dcsset:item xsi:type="dcsset:FilterItemComparison">'
        f'<dcsset:left xsi:type="dcscor:Field">{field}</dcsset:left>'
        '<dcsset:comparisonType>Equal</dcsset:comparisonType>'
        f'<dcsset:right xsi:type="xs:string">{value}</dcsset:right></dcsset:item></dcsset:filter>'
        '<dcsset:appearance><dcscor:item xsi:type="dcsset:SettingsParameterValue">'
        '<dcscor:parameter>ЦветТекста</dcscor:parameter>'
        '<dcscor:value xsi:type="v8ui:Color">web:Red</dcscor:value></dcscor:item>'
        '</dcsset:appearance></dcsset:item></ConditionalAppearance>')


def value_cases(version, row, emit, literals):
    tag = row["xmlTag"]
    if tag in ("CheckState", "Presentation"):
        body = ('<ChoiceList><xr:Item>'
                + (HOLE if tag == "Presentation" else "<xr:Presentation/>")
                + (HOLE if tag == "CheckState" else "<xr:CheckState>0</xr:CheckState>")
                + '<xr:Value xsi:type="FormChoiceListDesTimeValue"><Presentation/>'
                  '<Value xsi:type="xs:string">A</Value></xr:Value></xr:Item></ChoiceList>')
        item = rest.TEMPLATES["InputField"].replace(
            "<ContextMenu", "<DataPath>Data</DataPath>" + body + "<ContextMenu")
        template = fo.wrap_form_xml(version, child_items=item, attributes=rest.attr("Data", 41, "xs:string"))
        item_cases("InputField", template, tag, emit)
        mobile_cases(version, "MobileCommandBarForm", tag, emit)
        return
    host, = row["hosts"]
    if host == "MobileCommandBarForm":
        mobile_cases(version, host, tag, emit)
    elif host == "ValueListAttribute":
        attr = rest.attr("ProbeTarget", 41, "v8:ValueListType")
        template = fo.wrap_form_xml(version, attributes=attr.replace("</Attribute>", HOLE + "</Attribute>"))
        for kind in ("xs:string", "xs:boolean"):
            emit(host, template, kind, f'<Settings xsi:type="v8:TypeDescription">'
                 f'<v8:Type>{kind}</v8:Type></Settings>')
    elif host == "InputField":
        choice = tag == "ChoiceForm"
        kind = "cfg:CatalogRef." + CHOICE if choice else "ent:AccountType"
        body = HOLE if choice else (
            '<ChoiceList><xr:Item><xr:Presentation/><xr:CheckState>0</xr:CheckState>'
            '<xr:Value xsi:type="FormChoiceListDesTimeValue"><Presentation/>'
            + HOLE + '</xr:Value></xr:Item></ChoiceList>')
        item = rest.TEMPLATES[host].replace("<ContextMenu", "<DataPath>Data</DataPath>" + body + "<ContextMenu")
        template = fo.wrap_form_xml(version, child_items=item, attributes=rest.attr("Data", 41, kind))
        if choice:
            for name in CHOICE_FORMS:
                emit(host, template, name, element(tag, f"Catalog.{CHOICE}.Form.{name}"))
        else:
            for value in literals["AccountType"]:
                emit(host, template, "enum_" + value, f'<Value xsi:type="ent:AccountType">{value}</Value>',
                     control='<Value xsi:nil="true"/>')
    elif host == "ConditionalAppearanceForm":
        template = choice_list_form(version).replace("</Attributes>", HOLE + "</Attributes>")
        for value in ("A", "B"):
            emit(host, template, value, appearance(value))
    elif host == "GeographicalSchemaField":
        template = rest.render("", host, version, tag, "", HOLE)
        for label, fragment in rest.scalar(tag, row["modelType"], literals):
            alternative = (fragment.replace(' xsi:type="v8ui:Color"', "") if tag == "BorderColor"
                           else fragment.replace("<Output>", '<Output xsi:type="lf:UseOutput">'))
            emit(host, template, label, fragment, alternative=alternative)
    else:
        raise ValueError("unknown value host: " + host)


def cases(plan, version, literals, scene):
    if scene == "extension":
        return list(extension.cases(plan, version))
    if scene == "cells":
        return list(cells.cases(plan, version))
    out = lists.cases(plan, version, literals) if scene in (lists.SCENE, "all") else []

    def emit(host, template, label, fragment, *, control="", alternative=None):
        if template.count(HOLE) != 1 or host not in row["hosts"]:
            raise ValueError("invalid scene template: " + key)
        container = row.get("container", "")
        if isinstance(container, dict):
            container = container[host]
        case = rest.Case(key, host, row["modelType"], row["xmlTag"], label, fragment,
                         template.replace(HOLE, control), template.replace(HOLE, fragment),
                         evidence=row["shapeEvidence"], container=container, bags=True)
        if case.evidence == "candidate":
            if not alternative or alternative == fragment:
                raise ValueError("missing candidate alternative: " + key)
            alt = rest.replace(case, fragment=alternative, variant=template.replace(HOLE, alternative))
            case = rest.replace(case, alternatives=(alt,))
        out.append(case)

    for name, generate in (("forms", root_cases), ("commands", command_cases), ("values", value_cases)):
        if scene in (name, "all"):
            for key in FEATURES[name]:
                row = plan[key]
                generate(version, row, emit, literals)
    if scene in ("settings", "all"):
        out.extend(settings.cases(plan, version))
    if scene in ("cells", "all"):
        out.extend(cells.cases(plan, version))
    return out
