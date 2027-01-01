#!/usr/bin/env python3
"""Supplementary clean-room measurements for managed forms (#1622)."""

from __future__ import annotations

import argparse
import base64
import difflib
import gzip
import io
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
import uuid
import zipfile
import xml.etree.ElementTree as ET
from collections import Counter
from dataclasses import asdict, dataclass, replace
from functools import cache
from itertools import zip_longest
from pathlib import Path

import form_oracle as fo

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "crates/ibcmd-schema/data"
SEMANTICS = DATA / "edt-2025.2.3-feature-semantics.json"
MATRIX = DATA / "form-oracle-matrix-8.3.27-8.5.1-8.5.4.json"
TEMPLATES = {kind: snippet for kind, _, snippet in fo.CONTROL_KIND_TEMPLATES}
HOST_GROUP = {kind: group for kind, group, _ in fo.CONTROL_KIND_TEMPLATES}
HOSTS = ["Form", *TEMPLATES]
SHARED = {
    "FormField", "FormGroup", "Decoration", "Addition", "Group", "DataItem",
    "FormItem", "Visible", "Titled", "TitleStyle", "TooltipContainer",
    "EventHandler", "EventHandlerContainer", "AdditionContainer", "CommandBarHolder",
    "ContextMenuHolder", "ExtendedTooltipHolder", "FormItemContainer", "TableHolder",
}
STRUCTURED = {
    "LocalStringMapEntry", "AbstractDataPath", "Command", "Value", "TypeDescription",
    "FormChoiceListDesTimeValue", "ChoiceParameter", "FormChoiceParameterLink",
    "FormTypeLink", "FormAttribute", "FormCommand", "FormParameter", "FormItem",
}
SPECIAL = {
    "AbstractFormAttribute": "Attribute", "FormAttribute": "Attribute",
    "FormCommand": "Command", "FormParameter": "Parameter",
    "CommandHandler": "Command", "FormCommandHandlerContainer": "Command",
    "FormAttributeAdditionalColumns": "Attribute", "FormChoiceListDesTimeValue": "InputField",
    "FormChoiceParameterLink": "InputField", "FormTypeLink": "InputField",
    "ContextMenu": "ContextMenu", "AutoCommandBar": "AutoCommandBar",
    "AbstractDataPath": "InputField",
}
# A scene host names the declaration it measures; the element that carries it
# is shared with another host. Only the locators read this map, so a scene host
# stays a separate coordinate in the report.
ADOPTED = ("AdoptedForm", "AdoptedEvent", "AdoptedCommand")
HOST_TAG = {**dict.fromkeys(ADOPTED, "Form"),
            "DynamicListAttribute": "Attribute", "DynamicListTable": "Table",
            "DynamicListForm": "Form", "CatalogForm": "Form",
            "ChartOfCharacteristicTypesForm": "Form", "DocumentForm": "Form",
            "ReportForm": "Form", "SettingsComposerForm": "Form",
            "CommandInterfaceForm": "Form", "ConditionalAppearanceForm": "Form",
            "ValueListAttribute": "Attribute",
            **dict.fromkeys(("ChartSettingsAttribute", "GanttChartSettingsAttribute",
                             "DendrogramSettingsAttribute", "PlannerSettingsAttribute",
                             "GeographicalSchemaSettingsAttribute",
                             "GraphicalSchemeSettingsAttribute",
                             "SpreadsheetDocumentSettingsAttribute"), "Attribute"),
            "MobileCommandBarForm": "Form"}


def read(path):
    return json.loads(path.read_text(encoding="utf-8"))


def scene_module():
    """The scene definitions, imported on first use: they import this module."""
    import form_oracle_scenes_forms
    return form_oracle_scenes_forms


def xml_tag(key, name):
    aliases = {
        "displayImportance": "@DisplayImportance", "main": "MainAttribute",
        "modifiesStoredData": "ModifiesSavedData", "notDefaultUseAlwaysAttributes": "UseAlways",
        "settingsSavedData": "Save", "tablePath": "Columns",
        "id": "@id", "valueType": "Type", "formCommands": "Commands",
        "items": "ChildItems", "datapath": "DataPath", "autoFill": "Autofill",
    }
    special = {
        "AbstractFormAttribute.fillChecking": "FillCheck",
        "CheckBoxFieldExtInfo.equalElementsWidth": "EqualItemsWidth",
        "RadioButtonsFieldExtInfo.equalElementsWidth": "EqualColumnsWidth",
        "Decoration.formatted": "Title",
        "PageGroupExtInfo.scrollOnCompress851": "ScrollOnCompress",
        "TableHolder.autoTable": "Table",
        "FormAttribute.additionalColumns": "Columns",
        "AbstractDataPath.segments": "DataPath", "FormChoiceParameterLink.datapath": "ChoiceParameterLinks",
        "FormTypeLink.datapath": "TypeLink", "CommandHandler.name": "Action",
        "FormCommandHandlerContainer.handler": "Action",
    }
    if name == "associatedTableElementId8315":
        return "AssociatedTableElementId"
    if key.startswith(("EventHandler.", "EventHandlerContainer.")):
        return "Events"
    if key.startswith("FormChoiceListDesTimeValue."):
        return "ChoiceList"
    return special.get(key, aliases.get(name, fo.feature_to_xml_tag(name)))

# XML witnesses in tests/fixtures/**/Form.xml and the XML assertions in
# form_body/tests.rs, mssql_dump/tests.rs and form_root_tests.rs. This identifies
# a spelling and representation, never the hosts that will accept it.
XML_WITNESSES = frozenset("""
@id @DisplayImportance MainAttribute ModifiesSavedData UseAlways Save
Action Attributes AutoAddIncomplete AutoCellHeight AutoChoiceIncomplete AutoCommandBar
AutoMarkIncomplete AutoMaxHeight AutoMaxWidth Autofill AvailableTypes BackColor Border
BorderColor CellHyperlink ChildItems ChoiceButton ChoiceList ChoiceListButton
ChoiceParameterLinks ChoiceParameters ClearButton Columns ColumnsCount CommandBarLocation
CommandName Commands Comment ContextMenu CreateButton CurrentRowUse DataPath DefaultItem
DropListButton Edit EditFormat EditMode Enabled Events ExtendedEdit ExtendedTooltip
FixingInTable Font FooterDataPath FooterFont FooterHorizontalAlign FooterTextColor Format
FunctionalOptions GroupHorizontalAlign GroupVerticalAlign HeaderHorizontalAlign HeaderPicture
Height HeightInMonths HeightInTableRows HorizontalAlign HorizontalStretch InputHint KeyParameter
MarkNegatives MarkRequiredComplete MaxHeight MaxWidth MultiLine MultipleValueDataPath
MultipleValuePresentDataPath NonselectedPictureText OpenButton Parameters PasswordMode Picture
PictureSize QuickChoice ReadOnly Representation RowFilter RowPictureDataPath SavedData
ScrollOnCompress SearchControlAddition SearchStringAddition Shortcut ShowCommandBar ShowInFooter
ShowInHeader SkipOnInput SpinButton TextColor Title TitleBackColor TitleDataPath TitleFont
TitleHeight TitleLocation TitleTextColor ToolTip ToolTipRepresentation Type UseAlternationRowColorBWA
UserVisible ValuesPicture VerticalAlign VerticalStretch ViewMode ViewStatusAddition Visible
Width WidthInMonths FillCheck EqualItemsWidth EqualColumnsWidth AssociatedTableElementId
Table ComplexSettingsViewMode CurrentPageNumber Scale
""".split())


ELEMENT_TYPES = {cls + ".type" for cls in ("Addition", "Decoration", "FormField", "FormGroup")}
CHECK_HOSTS = {"RepresentableDocumentField", "RowActionsPanel", "SelectedItemsActionsPanel"}


def inventory():
    """Separate source coverage from the potentially many measurements per key."""
    package = next(p for p in read(SEMANTICS)["packages"] if p["resource"] == "model/Form.xcore")
    prior = read(MATRIX)["platforms"][0]["properties"]
    groups = {"skipped_no_probe_generator": "A", "skipped_complex_reference": "B"}
    plan = {}
    for classifier in package["classifiers"]:
        cls = classifier["name"]
        for feature in classifier["features"]:
            name, kind = feature["name"], feature["modelType"]
            key = f"{cls}.{name}"
            if key in plan:
                raise ValueError(f"duplicate feature {key}")
            old = prior.get(cls, {}).get(name)
            group = "C" if old is None else "phase0" if "probes" in old else groups[old["status"]]
            row = plan[key] = dict(group=group, modelType=kind, hosts=[], account="supplement",
                                   xmlTag=xml_tag(key, name), collection=feature["upperBound"] is None)
            row["shapeEvidence"] = "repository" if row["xmlTag"] in XML_WITNESSES else "candidate"
            if key in ELEMENT_TYPES:
                row.update(account="not_probed", status="not_probed", elementName=True,
                           reason="type is the host element name")
                continue
            if group == "phase0":
                row["account"] = "phase0"
                # Repeat sparse domains and lists at the original generator's cap.
                if cls not in SHARED and len(old["probes"]) not in (1, 12) and kind != "int":
                    continue
            if group == "C" and "transient" in feature["qualifiers"]:
                row["account"] = "transient"
                continue
            if (group == "B" and kind not in STRUCTURED or
                    group == "C" and cls not in SPECIAL and cls not in SHARED or
                    key == "FormAttribute.extInfo"):
                row.update(account="not_probed", status="not_probed", reason="stage 2")
                continue
            if key == "TableHolder.autoTable":
                row["hosts"] = ["GanttChartField"]
            elif key == "Decoration.formatted":
                row["hosts"] = [h for h in HOSTS if HOST_GROUP.get(h) == "Decoration"]
            elif cls in SHARED:
                row["hosts"] = HOSTS
            elif cls in SPECIAL:
                row["hosts"] = [SPECIAL[cls]]
            else:
                row["hosts"] = [fo.XCORE_CLASS_TO_HOST[cls]]
    if len(plan) != 919:
        raise ValueError("unexpected Form.xcore catalogue")
    return plan


class Uncertain(ValueError):
    """The native outputs cannot establish a unique measurement."""


def wire(value):
    if isinstance(value, list):
        return subtree(value)
    return value.to_compact() if isinstance(value, fo.BraceString) else value


def diff(left, right, path=""):
    if left == right:
        return []
    if not isinstance(left, list) or not isinstance(right, list):
        change = dict(path=path, control=wire(left), probe=wire(right))
        if isinstance(left, list) or isinstance(right, list):
            change.update(kind="replacement", control=subtree(left), probe=subtree(right))
        return [change]
    if len(left) == len(right):
        return [d for i, (a, b) in enumerate(zip(left, right))
                for d in diff(a, b, f"{path}[{i}]")]
    # Count both edges independently. An overlap admits several placements.
    limit = min(len(left), len(right))
    prefix = next((i for i in range(limit) if left[i] != right[i]), limit)
    suffix = next((i for i in range(limit) if left[-1-i] != right[-1-i]), limit)
    start = min(prefix, limit - suffix)
    a, b = left[start:len(left)-suffix], right[start:len(right)-suffix]
    return [dict(kind="region", path=path, start=start, slide=[start, prefix],
                 controlLength=len(a), probeLength=len(b), control=wire(a), probe=wire(b))]


def walk(tree, path=""):
    yield path, tree
    if isinstance(tree, list):
        for i, child in enumerate(tree):
            yield from walk(child, f"{path}[{i}]")


def record(tree, host, identifier):
    local = HOST_TAG.get(host, host)
    if local == "Form":
        if isinstance(tree, list) and tree:
            revision, *contents = tree
            if isinstance(revision, str) and contents:
                form, *_ = contents
                if isinstance(form, list):
                    # The panels and the attributes' settings are siblings of
                    # the root record (form-writer: format_native_form_body).
                    if host in ("CommandInterfaceForm", "ConditionalAppearanceForm", *ADOPTED):
                        return "", tree
                    return next((p, node) for p, node in walk(tree) if node is form)
        raise Uncertain("unknown form envelope")

    def matches(node):
        if not isinstance(node, list) or fo.BraceString("ProbeTarget") not in node:
            return False
        if local == "Parameter":
            return identifier is None and any(isinstance(x, list) and x
                                               and x[0] == fo.BraceString("Pattern") for x in node)
        if not identifier:
            return False
        if local == "Attribute":
            return [identifier] in node
        if local == "Column":
            return identifier in node
        return any(x == identifier or
                   (isinstance(x, list) and len(x) == 2 and x[0] == identifier
                    and isinstance(x[1], str) and fo.UUID_RE.fullmatch(x[1]))
                   for x in node)

    hits = [(path, node) for path, node in walk(tree) if matches(node)]
    if not hits:
        raise Uncertain("record not found")
    if len(hits) != 1:
        raise Uncertain("multiple matching records")
    return hits[0]


def locate(tree, host, identifier):
    return record(tree, host, identifier)[1]


@dataclass(frozen=True)
class Case:
    key: str
    host: str
    kind: str
    tag: str
    label: str
    fragment: str
    control: str
    variant: str
    evidence: str = "repository"
    alternatives: tuple = ()
    selected: bool = False
    #: Slash-separated child names between the host and the property.
    container: str = ""
    #: Read a property bag by its pair keys instead of by the position of its
    #: pairs. Stage 1 cases keep their archived positional records.
    bags: bool = False
    #: The first uuid identifies a metadata reference. Older archives also
    #: list the type description uuid, whose payload contains only type ids.
    redact: tuple = ()
    #: A cell probe patches a stored body instead of supplying a form. The
    #: anchor is the body path of the cell, and a cell the body lacks is
    #: published as absent with the reason.
    cells: bool = False
    #: The cell's path inside the record, and the record's own path in the body.
    #: The report publishes the cell's place, the reader needs both.
    anchor: str = ""
    record: str = ""
    absent: str = ""
    #: The row of the control's own value: it is published with what the
    #: export shows for it, not as a slot.
    controlValue: bool = False
    #: A record with no cell of its own: the place of the record is the
    #: evidence, and `fragment` names the kind the record must have.
    placeOnly: bool = False

    @property
    def name(self):
        return "Probe" + fo.sha256_text(json.dumps([self.key, self.host, self.label]))[:20]


#: The fields a scene adds to a case. Stage 1 never sets them, so a stage 1
#: pair keeps exactly the fields it had before the scenes, and its evidence
#: digest does not move.
SCENE_FIELDS = ("container", "bags", "redact", "cells", "anchor", "record", "absent",
                "controlValue", "placeOnly")


def case_inputs(case):
    """The archived inputs of a case, with a scene field only where it is set."""
    inputs = asdict(replace(case, alternatives=()))
    for name in SCENE_FIELDS:
        if inputs[name] == getattr(Case, name):
            del inputs[name]
    return inputs


def target(root, host):
    tag = HOST_TAG.get(host, host)
    if tag == "Form":
        return root
    hits = [x for x in root.iter() if x.get("name") == "ProbeTarget"
            and x.tag.split("}")[-1] == tag]
    if len(hits) != 1:
        raise Uncertain("XML target missing or duplicated")
    return hits[0]


def host_node(element, container):
    """The element that carries the property: each path component must be unique."""
    if not container:
        return element
    for name in container.split("/"):
        hits = [x for x in element if x.tag.split("}")[-1] == name]
        if len(hits) != 1:
            raise Uncertain("property container missing or duplicated")
        element = hits[0]
    return element


def property_values(node, tag):
    if tag.startswith("@"):
        return [node.get(tag[1:])] if tag[1:] in node.attrib else []
    def value(element):
        if not len(element) and not element.attrib:
            return (element.text or "").strip()
        # Compare structure independently of native pretty-printing and
        # attribute order. Text inside a leaf remains part of the input.
        for x in element.iter():
            if len(x) and not (x.text or "").strip():
                x.text = None
            if not (x.tail or "").strip():
                x.tail = None
            x.attrib = dict(sorted(x.attrib.items()))
        return ET.tostring(element, encoding="unicode")
    return [value(x) for x in node if x.tag.split("}")[-1] == tag]


XSI_TYPE = "{http://www.w3.org/2001/XMLSchema-instance}type"


def compare_export(source, exported, path, additions):
    """Check the supplied tree in order, retaining writer-added facets separately."""
    if source.tag != exported.tag:
        return False
    for key, value in source.items():
        if key == XSI_TYPE and key not in exported.attrib:
            continue
        if exported.get(key) != value:
            return False
    for key, value in exported.items():
        if key not in source.attrib:
            additions.append(dict(path=path + "/@" + key, value=value))
    a, b = source.text or "", exported.text or ""
    if a != b:
        if path == "AssociatedTableElementId" and a.isdecimal() and b.startswith(a + ":") and \
                fo.UUID_RE.fullmatch(b[len(a)+1:]):
            additions.append(dict(path=path, value=b))
        elif not (len(source) and not a.strip() and not b.strip()):
            return False
    children = []
    for child in exported:
        name = child.tag.split("}")[-1]
        if (name in ("NumberQualifiers", "StringQualifiers", "DateQualifiers", "BinaryDataQualifiers")
                and not any(x.tag == child.tag for x in source)):
            additions.append(dict(path=path + "/" + name, value=ET.tostring(child, encoding="unicode")))
        else:
            children.append(child)
    return len(source) == len(children) and all(
        (a.tail or "").strip() == (b.tail or "").strip() and
        compare_export(a, b, path + f"/{a.tag.split('}')[-1]}[{i}]", additions)
        for i, (a, b) in enumerate(zip(source, children)))


def omitted_children(source, exported, tag):
    """Recognize deletion of a nested input when the parent reverts to the control."""
    def subset(a, b):
        if a.tag != b.tag or a.attrib != b.attrib or (a.text or "").strip() != (b.text or "").strip():
            return False
        children = iter(a)
        return all(any(subset(x, y) for x in children) for y in b)

    left = [x for x in source if x.tag.split("}")[-1] == tag]
    right = [x for x in exported if x.tag.split("}")[-1] == tag]
    return (len(left) == len(right) == 1 and len(list(left[0].iter())) > len(list(right[0].iter()))
            and subset(left[0], right[0]))


def expanded_types(xml, host, container=""):
    """Resolve QName text in type descriptions with the declarations in scope."""
    namespaces = {}
    stream = ET.iterparse(io.StringIO(xml), events=("start-ns", "end-ns", "end"))
    stack = []

    def resolve(name):
        prefix, _, local = name.rpartition(":")
        uri = namespaces.get(prefix)
        return "{" + uri + "}" + local if uri else name

    for event, item in stream:
        if event == "start-ns":
            prefix, uri = item
            stack.append((prefix, namespaces.get(prefix)))
            namespaces[prefix] = uri
        elif event == "end-ns":
            prefix, previous = stack.pop()
            namespaces[prefix] = previous
        else:
            if item.tag.split("}")[-1] == "Type" and item.text and ":" in item.text:
                item.text = resolve(item.text)
            if XSI_TYPE in item.attrib:
                item.set(XSI_TYPE, resolve(item.get(XSI_TYPE)))
    return host_node(target(stream.root, host), container)


def bindings(node):
    return [(e.attrib["name"], e.text or "") for e in node.findall("{*}Events/{*}Event")]


def event_delta(case, source, exported, control_xml):
    before, after = bindings(source), bindings(exported)
    if before and sorted(before) == sorted(after):
        return {"exportReordered": True} if before != after else {}
    # An older handler pair can lose an unchanged sibling on both sides.
    # Retain only an intact, independently varied binding.
    if case.key == EVENT_HANDLER and after:
        control = bindings(target(ET.fromstring(case.control), case.host))
        previous = bindings(target(ET.fromstring(control_xml), case.host))
        changed = set(before) - set(control)
        dropped = set(before) - set(after)
        if (len(changed) == 1 and changed <= set(after) < set(before)
                and set(control) - set(previous) == dropped and set(previous) < set(control)):
            return {"droppedEvents": sorted(name for name, _ in dropped)}
    return None


def export_delta(case, source, exported, supplied, values, export_xml, control_xml):
    delta = {}
    if len(supplied) == 1 and len(values) > 1 and len(set(values)) == 1:
        delta["repetitionCount"] = len(values)
        del values[1:]
    if not supplied:
        return delta
    if (case.key == "FormField.editMode" and supplied == ["Auto"] and values == ["EnterOnInput"]
            and property_values(exported, "AutoEditMode") == ["true"]):
        return dict(delta, exportAdditions=[dict(path="AutoEditMode", value="true")])

    def elements(node):
        return [x for x in node if x.tag.split("}")[-1] == case.tag]

    if case.tag == "Events":
        comparison = event_delta(case, source, exported, control_xml)
        if comparison is not None:
            return dict(delta, **comparison)
    left, right = elements(source), elements(exported)
    if "repetitionCount" in delta:
        right = right[:1]
    if any(XSI_TYPE in y.attrib or y.tag.split("}")[-1] == "Type" for x in left for y in x.iter()):
        a = elements(expanded_types(case.variant, case.host, case.container))
        b = elements(expanded_types(export_xml, case.host, case.container))[:len(right)]

        def types(nodes, parent=""):
            seen = Counter()
            for node in nodes:
                seen[node.tag] += 1
                path = f"{parent}/{node.tag}[{seen[node.tag]}]"
                if XSI_TYPE in node.attrib:
                    yield path, node.get(XSI_TYPE)
                yield from types(node, path)

        changes = []
        resolved, raw_types, resolved_types = (dict(types(nodes)) for nodes in (a, right, b))
        for path, raw in types(left):
            out, actual = raw_types.get(path), resolved_types.get(path)
            if raw != out or resolved[path] != actual:
                changes.append(dict(path=path, supplied=raw, exported=out,
                                    suppliedType=resolved[path], exportedType=actual))
        if changes:
            delta["typeChanges"] = changes
        left, right = a, b
    elif supplied == values:
        return delta
    if not values:
        return delta
    additions = []
    if left and len(left) == len(right) and all(compare_export(a, b, case.tag, additions)
                                                  for a, b in zip(left, right)):
        if additions:
            delta["exportAdditions"] = additions
        return delta
    if len(supplied) == len(values) == 1:
        delta["normalized"] = {supplied[0]: values[0]}
    else:
        delta["normalized"] = {json.dumps(supplied): json.dumps(values)}
    return delta


def observe(item, case):
    exported = host_node(target(ET.fromstring(item["exported_xml"]), case.host), case.container)
    order = [x.tag.split("}")[-1] for x in exported]
    values = property_values(exported, case.tag)
    result = dict(bodySha256=fo.sha256_text(item["raw_body"]), tagOrder=order,
                  xmlExport="present" if values else "omitted", xmlValues=values)
    if case.tag == "Events":
        result["exportedEvents"] = [e.get("name") for e in exported.findall("{*}Events/{*}Event")]
    return result


def marker(case, before, after, prefix, change):
    """Only a literal from the changed input can witness a newly added value."""
    if len(set(change["slide"])) != 1:
        return None
    literal = case.label.removeprefix("enum_")
    if (not literal or literal in ("true", "false") or
            not re.search(r'(?:>|")' + re.escape(literal) + r'(?:<|")', case.fragment)):
        return None
    def matches(tree):
        return [(p, wire(x)) for p, x in walk(tree)
                if x == literal or x == fo.BraceString(literal)]
    hits = matches(after)
    if len(hits) != 1 or matches(before):
        return None
    path, value = hits[0]
    start = change["start"]
    if any(path.startswith(prefix + change["path"] + f"[{i}]")
           for i in range(start + change["controlLength"], start + change["probeLength"])):
        return dict(path=path[len(prefix):], probe=value, control="<absent>")
    return None


def subtree(node):
    """Preserve brace quoting in list values, independently of JSON encoding."""
    if isinstance(node, fo.BraceString):
        return '"' + node.value.replace('"', '""') + '"'
    if isinstance(node, list):
        return "{" + ",".join(map(subtree, node)) + "}"
    return node


def redact_reference(text, ref_type):
    """Only the third member of an MDObjectRef is a run-specific object id."""
    return re.sub(r'(\{"#",' + re.escape(ref_type) + r',)[0-9a-f-]{36}\}',
                  r'\g<1><uuid>}', text, flags=re.I)


# ---------------------------------------------------------------------------
# Property bags: a declared count, then that many key/value pairs
# ---------------------------------------------------------------------------
#
# The platform stores two shapes, and both are read by their own structure:
#
# * a named bag is its own list, `{0,<count>,"Name",<value>,…}`, with the
#   count at member 1 and a string name for every pair -- the settings of a
#   dynamic list attribute;
# * a numbered bag sits inline in a longer record, `<count>,<key>,<value>,…`,
#   with an ascending integer key for every pair and the rest of the record
#   behind it -- a table's properties and a form root's.
#
# A pair value is always a typed value: a list led by one of the quoted type
# letters. A version and an ordered list can look just like count and pairs.
# Only read bags at the declared (record path, count member) for each host.
BAG_PLACES = {"Form": ("", 18), "Table": ("", 54), "Attribute": ("[14]", 1)}

#: The quoted first members a stored typed value can begin with.
VALUE_TYPES = frozenset({"S", "N", "B", "#", "U", "D", "R", "L"})


def typed_value(node):
    """A stored typed value: a list led by one of the quoted type letters."""
    return (isinstance(node, list) and bool(node)
            and isinstance(node[0], fo.BraceString) and node[0].value in VALUE_TYPES)


def pair_key(pair):
    """The name or the number one bag pair declares."""
    key, _ = pair
    return key.value if isinstance(key, fo.BraceString) else key


def bag_entries(node, start, count, *, named):
    """The pairs of a bag whose count is `node[start]`, or None.

    A pair is a key and a typed value. A named bag keys its pairs by string; a
    numbered bag by an integer in ascending order, which a coincidence does
    not reproduce. Nothing here asks which property a pair stores.
    """
    if count < 0 or start < 0 or start + 1 + 2 * count > len(node):
        return None
    pairs = []
    previous = None
    for index in range(count):
        key = node[start + 1 + 2 * index]
        value = node[start + 2 + 2 * index]
        if not typed_value(value):
            return None
        if named:
            if not isinstance(key, fo.BraceString) or not key.value:
                return None
        else:
            if not isinstance(key, str) or not key.isdigit():
                return None
            number = int(key)
            if previous is not None and number <= previous:
                return None
            previous = number
        pairs.append((key, value))
    return pairs


def named_bag(node):
    """A named bag `{0,<count>,"Name",<value>,…}`: its count at member 1.

    The declared count must account for the whole list, so a record that only
    starts with a number is not one. An empty bag has a count of zero and no
    pairs, which lets it meet the pairs of the other side.
    """
    if not isinstance(node, list) or len(node) < 2:
        return None
    if not isinstance(node[0], str) or not node[0].isdigit():
        return None
    count = node[1]
    if not isinstance(count, str) or not count.isdigit():
        return None
    if len(node) != 2 + 2 * int(count):
        return None
    return bag_entries(node, 1, int(count), named=True)


def bag_starts(node, start=None):
    """Every member index at which `node` declares a numbered bag.

    A count of zero is a start too, so an empty bag on one side can meet the
    pairs of the other. The pairs must fit, so a stray number followed by
    anything but ascending integer keys and typed values is not a start.
    """
    starts = {}
    for index in range(len(node)) if start is None else (start,):
        if index >= len(node):
            continue
        member = node[index]
        if not isinstance(member, str) or not member.isdigit():
            continue
        pairs = bag_entries(node, index, int(member), named=False)
        if pairs is not None:
            starts[index] = pairs
    return starts


def inline_bag(before, after, start=None):
    """The one numbered bag both records declare at the same start, with a change.

    The start must be the same member on both sides: a number that only one
    record carries is not evidence of a bag. A start whose pairs do not differ
    explains no change and is skipped. Two starts that both explain one change
    are not a guess, so the walk refuses them.
    """
    left, right = bag_starts(before, start), bag_starts(after, start)
    found = []
    for start in sorted(set(left) & set(right)):
        if not left[start] and not right[start]:
            continue
        if left[start] != right[start]:
            # A growing bag cannot consume part of the old tail (or vice
            # versa). The count alone cannot distinguish that from a scalar.
            shift = 2 * (len(right[start]) - len(left[start]))
            growth = len(after) - len(before)
            if (shift > 0 and growth < shift) or (shift < 0 and growth > shift):
                raise Uncertain("inconsistent property bag alignment")
            found.append((start, left[start], right[start]))
    if len(found) > 1:
        raise Uncertain("more than one property bag holds the change")
    return found[0] if found else None


def bag_key(change):
    """The coordinate of one bag member, so a reader need not parse a position.

    The separator is a dot, as everywhere else in the report: a slash after a
    bracket reads as an absolute path to the corpus check.
    """
    return f"{change['bagPath']}[{change['bagStart']}].{change['bagKey']}"


def names_wire(names):
    """A list of pair names in the brace spelling the report uses for wires."""
    return "{" + ",".join(json.dumps(name, ensure_ascii=False) for name in names) + "}"


def bag_diff(control, probe, path="", *, host=None):
    """Positional changes outside a bag; inside one, one change per bag key.

    An inserted pair shifts every later position, so a positional comparison
    would report a region whose shape depends on the fields in use. The pairs
    are compared as a mapping instead: an inserted pair is one added key, and
    the record behind the bag is compared at its own place, without the shift.
    """
    positional, bags = [], []
    # A standalone inline bag can be compared without a host. Measurements
    # always supply the host, including hosts with no bag.
    local = HOST_TAG.get(host, host)
    if host in ("CommandInterfaceForm", "ConditionalAppearanceForm"):
        local = host
    if host is not None and local not in BAG_PLACES:
        return diff(control, probe, path), []
    bag_path, count = BAG_PLACES.get(local, ("", None))

    def visit(before, after, path):
        if before == after:
            return
        if not isinstance(before, list) or not isinstance(after, list):
            positional.extend(diff(before, after, path))
            return
        found = None
        if path == bag_path:
            if local == "Attribute":
                named_before, named_after = named_bag(before), named_bag(after)
                if named_before is not None and named_after is not None:
                    visit(before[0], after[0], f"{path}[0]")
                    bags.extend(bag_changes(path, count, named_before, named_after))
                    return
            else:
                found = inline_bag(before, after, count)
        if found is None:
            if len(before) != len(after):
                positional.extend(diff(before, after, path))
                return
            for index, (left, right) in enumerate(zip(before, after)):
                visit(left, right, f"{path}[{index}]")
            return
        start, pairs_before, pairs_after = found
        bags.extend(bag_changes(path, start, pairs_before, pairs_after))
        for index in range(start):
            visit(before[index], after[index], f"{path}[{index}]")
        # The record goes on behind the bag. A pair that grew it must not
        # move the place of a member the probe did not touch.
        head = start + 1
        offset = head + 2 * len(pairs_before)
        before_tail = before[offset:]
        after_tail = after[head + 2 * len(pairs_after):]
        if len(before_tail) != len(after_tail):
            region, = diff(before_tail, after_tail, path)
            region["start"] += offset
            region["slide"] = [i + offset for i in region["slide"]]
            positional.append(region)
            return
        for index, (left, right) in enumerate(zip(before_tail, after_tail)):
            visit(left, right, f"{path}[{offset + index}]")

    visit(control, probe, path)
    return positional, bags


def bag_changes(path, start, before, after):
    """The pairs of one bag that were added, removed or changed, by key."""
    control = {pair_key(pair): pair[1] for pair in before}
    probe = {pair_key(pair): pair[1] for pair in after}
    if len(control) != len(before) or len(probe) != len(after):
        raise Uncertain("property bag repeats a key")
    changes = [bag_change(path, start, key, "<absent>", probe[key])
               for key in (pair_key(pair) for pair in after) if key not in control]
    changes += [bag_change(path, start, key, control[key], "<absent>")
                for key in (pair_key(pair) for pair in before) if key not in probe]
    changes += [bag_change(path, start, key, control[key], probe[key])
                for key in (pair_key(pair) for pair in before)
                if key in probe and control[key] != probe[key]]
    kept = [pair_key(pair) for pair in before if pair_key(pair) in probe]
    if kept != [pair_key(pair) for pair in after if pair_key(pair) in control]:
        changes.append(dict(kind="bagOrder", path=path, bagPath=path, bagStart=start,
                            bagKey="", control=names_wire(kept),
                            probe=names_wire(pair_key(pair) for pair in after
                                             if pair_key(pair) in control)))
    return changes


def bag_change(path, start, key, control, probe):
    """One pair of a property bag, compared as a value rather than a position."""
    change = dict(kind="bag", path=path, bagPath=path, bagStart=start, bagKey=key,
                  control=wire(control), probe=wire(probe))
    document = value_documents(control, probe)
    if document:
        change.update(document, kind="bagDocument", control=None, probe=None)
    return change


# ---------------------------------------------------------------------------
# Documents stored inside a value: header bytes, then an XML tree
# ---------------------------------------------------------------------------

#: The prefix the platform puts in front of base64 bytes inside a value.
BASE64_TOKEN = "#base64:"


def document_token(node):
    """True when the value is a base64 document token, bare or typed."""
    if not isinstance(node, list) or not node:
        return False
    if isinstance(node[0], fo.BraceString):
        return node[0].value == "#"
    # A value written inline in a region carries the token without the typed
    # wrapper a property bag member has: `{#base64:...}`, not `{"#",uuid,...}`.
    return len(node) == 1 and isinstance(node[0], str) and node[0].startswith(BASE64_TOKEN)


def value_bytes(node):
    """The bytes a typed value carries, or None when it carries none."""
    if not isinstance(node, list) or not node:
        return None
    if isinstance(node[0], fo.BraceString):
        kind = node[0].value
        if kind == "S" and len(node) == 2 and isinstance(node[1], fo.BraceString):
            text = node[1].value
        elif (kind == "#" and len(node) == 3 and isinstance(node[2], list) and len(node[2]) == 1
              and isinstance(node[2][0], str) and node[2][0].startswith(BASE64_TOKEN)):
            text = node[2][0][len(BASE64_TOKEN):]
        else:
            return None
    elif document_token(node):
        text = node[0][len(BASE64_TOKEN):]
    else:
        return None
    try:
        return base64.b64decode("".join(text.split()), validate=True)
    except ValueError as exc:
        if document_token(node):
            raise Uncertain("invalid base64 document") from exc
        return None


def value_document(node):
    """The document a stored value frames: the bytes before it and its tree.

    A stored document begins after a few header bytes the collector does not
    decode, so they stay a header rather than becoming a guess.
    """
    data = value_bytes(node)
    if data is None:
        return None
    start = data.find(b"<")
    if start < 0:
        if document_token(node):
            raise Uncertain("missing XML document")
        return None
    try:
        return data[:start], ET.fromstring(data[start:].rstrip(b" \t\r\n\x00"))
    except (ET.ParseError, LookupError, ValueError) as exc:
        raise Uncertain("invalid XML document") from exc


def framing(raw):
    """Header bytes the collector does not decode, kept as they are."""
    return dict(length=len(raw), hex=raw.hex())


def value_documents(control, probe):
    """The elements of the documents two values frame that differ, or None."""
    left, right = value_document(control), value_document(probe)
    if left is None and right is None:
        for value in (control, probe):
            for path, member in walk(value):
                if path and (value_document(member) or
                             isinstance(member, str) and member.startswith(BASE64_TOKEN)):
                    raise Uncertain("unresolved embedded document")
        return None
    if ((left is None and control != "<absent>") or (right is None and probe != "<absent>")
            or (left and right and control[:-1] != probe[:-1])):
        raise Uncertain("incompatible document values")
    header = dict(control=framing(left[0]) if left else None,
                  probe=framing(right[0]) if right else None)
    elements = element_changes(left[1] if left else None, right[1] if right else None)
    if not elements and header["control"] == header["probe"] and control != probe:
        raise Uncertain("unresolved document wire change")
    return dict(header=header, elements=elements)


def scrubbed(node):
    """A copy of a value with every document it frames replaced by a digest.

    A region holds a stored document as a bare member. The report keeps the
    shape of the value and the digest, never the document or its base64.
    """
    if value_document(node):
        return fo.BraceString("sha256:" + fo.sha256_text(wire(node)))
    return [scrubbed(member) for member in node] if isinstance(node, list) else node


def element_changes(control, probe, path=""):
    """Compare children in document order, without inferring identities from text."""
    element = probe if probe is not None else control
    path = path or element.tag.split("}")[-1]
    if (control is None or probe is None or control.tag != probe.tag
            or control.attrib != probe.attrib or control.tail != probe.tail
            or (control.text != probe.text and
                (len(control) == len(probe) or (control.text or "").strip() or (probe.text or "").strip()))):
        return [dict(path=path, control=slim_element(control) if control is not None else None,
                     probe=slim_element(probe) if probe is not None else None)]
    changes = []
    for index, (left, right) in enumerate(zip_longest(control, probe)):
        child = right if right is not None else left
        tag = child.tag.split("}")[-1]
        suffix = f"[{index}]" if max(len(control), len(probe)) > 1 else ""
        changes.extend(element_changes(left, right, f"{path}.{tag}{suffix}"))
    return changes


def split_noise(changes, calibration, case):
    if not isinstance(calibration, dict):
        calibration = {"paths": calibration}
    paths = set(calibration.get("paths", ()))
    unstable = set(calibration.get("unstable", ()))
    literals = set(re.findall(r'>([^<>]+)<|="([^"]+)"', case.fragment))
    tokens = {a or b for a, b in literals} | {case.label.removeprefix("enum_")}
    if "true" in tokens:
        tokens.add("1")
    if "false" in tokens:
        tokens.add("0")
    noise, stable = [], []
    conflict = False
    for d in changes:
        path = d["path"]
        if not any(path.startswith(p) or p.startswith(path) for p in paths | unstable):
            stable.append(d)
            continue
        noise.append(d)
        if (path not in paths or "kind" in d or d["control"].startswith("{") or
                d["probe"].startswith("{") or d["probe"].strip('"') in tokens):
            conflict = True
            stable.append(d)
    return noise, stable, conflict


def nested(tree, path):
    """The node at a body path: a list of list indexes."""
    for index in path:
        tree = tree[index]
    return tree


def cell_tree(body, case):
    """The cell node of a stored body: the record's path, then the cell's own."""
    tree = fo.parse_brace_ast(body["raw_body"])
    if case.record:
        tree = nested(tree, [int(x) for x in re.findall(r"\[(\d+)\]", case.record)])
    return nested(tree, [int(x) for x in re.findall(r"\[(\d+)\]", case.anchor)])


def shows(root, case):
    """Read only a direct scalar property of the unique named probe."""
    cells = scene_module().cells
    spec = cells.FEATURES[case.key]
    owner = spec.get("owner", spec["host"])
    tag = spec.get("exportTag", spec["tag"])
    namespace = root.tag[:-len("Form")]
    nodes = [node for node in root.iter() if node.get("name") == cells.PROBE_NAME]
    if len(nodes) != 1 or nodes[0].tag != namespace + owner:
        raise Uncertain("expected one named " + owner)
    values = nodes[0].findall(namespace + tag)
    if not values:
        return None
    if len(values) != 1 or values[0].attrib or len(values[0]):
        raise Uncertain("expected one scalar " + tag)
    return values[0].text or ""


def export_changes(before, after, path=""):
    """Align siblings by content and retain significant text and attributes."""
    def name(node):
        return node.tag.split("}")[-1]

    def text(value):
        return value if value and value.strip() else ""

    def shape(node):
        return (node.tag, tuple(sorted(node.attrib.items())), text(node.text), text(node.tail),
                tuple(shape(child) for child in node))

    def value(node):
        if node.attrib or len(node) or text(node.tail):
            return ET.tostring(node, encoding="unicode")
        return text(node.text)

    here = path or name(before)
    old, new = shape(before), shape(after)
    changes = []
    if old[0] != new[0]:
        changes.append(dict(path=here, control=old[0], probe=new[0]))
    for key in sorted(before.attrib.keys() | after.attrib.keys()):
        if before.get(key) != after.get(key):
            changes.append(dict(path=here + ".@" + key, control=before.get(key), probe=after.get(key)))
    for index, suffix in ((2, ""), (3, ".tail")):
        if old[index] != new[index]:
            changes.append(dict(path=here + suffix, control=old[index], probe=new[index]))

    repeated = Counter(map(name, before)) | Counter(map(name, after))

    def child_path(node, index):
        tag = name(node)
        return here + "." + tag + (f"[{index}]" if repeated[tag] > 1 else "")

    for kind, a, b, c, d in difflib.SequenceMatcher(None, old[4], new[4], autojunk=False).get_opcodes():
        if kind == "equal":
            continue
        gone, come = before[a:b], after[c:d]
        if [node.tag for node in gone] == [node.tag for node in come]:
            for i, (left, right) in enumerate(zip(gone, come), a):
                changes += export_changes(left, right, child_path(left, i))
            continue
        changes += [dict(path=child_path(node, i), control=value(node), probe=None)
                    for i, node in enumerate(gone, a)]
        changes += [dict(path=child_path(node, i), control=None, probe=value(node))
                    for i, node in enumerate(come, c)]
    return changes


def absent_result(result, case, control):
    if control and control.get("raw_body"):
        reason = scene_module().cells.absence(control["raw_body"], case.key)
        if reason:
            return dict(result, status="absent", reason=reason,
                        controlBodySha256=fo.sha256_text(control["raw_body"]))
    return dict(result, status="unproven", reason="no verified record boundary")


def witnessed(control, panel):
    if not control.get("witness_xml") or (panel and not control.get("untouched_xml")):
        return False
    scene_module().cells.check_witness(control)
    return True


def measure_place(case, control, variant, error):
    """A record with no cell of its own: its place in the body is the evidence."""
    result = dict(feature=case.key, hostKind=case.host, modelType=case.kind,
                  xmlTag=case.tag, label=case.label, xml=case.fragment,
                  shapeEvidence=case.evidence, cellPath=case.anchor, exportProbe=True,
                  placeOnly=True, inputSha256=fo.sha256_text(case.variant),
                  controlSha256=fo.sha256_text(case.control))
    if error:
        return dict(result, status="not_probed", reason=str(error))
    if case.absent:
        return absent_result(result, case, control)
    if not control or not variant or not case.anchor or not case.record:
        return dict(result, status="unproven", reason="missing original table or panel evidence")
    cells = scene_module().cells
    record, anchor, reason = cells.holder_place(control["raw_body"], case.key)
    if (record, anchor, reason) != (case.record, case.anchor, "") or not witnessed(variant, True):
        return dict(result, status="unproven", reason="unverified table panel")
    if cells.transplant(control["raw_body"], cells.HOLDERS[case.key]["kind"]) != variant["raw_body"]:
        return dict(result, status="unproven", reason="unexpected transplanted body")
    result["cell"] = dict(path=case.anchor, control=case.fragment, probe="")
    return dict(result, status="measured_place")


def measure_export(case, control, variant, error):
    """A record measured by patching a cell of the stored body and exporting it.

    The XML here is the export's answer, not the input: the platform writes
    these properties and drops them on import, so the element that answers a
    patched cell names the property that cell holds.
    """
    result = dict(feature=case.key, hostKind=case.host, modelType=case.kind,
                  xmlTag=case.tag, label=case.label, xml=case.fragment,
                  shapeEvidence=case.evidence, cellPath=case.anchor, exportProbe=True,
                  inputSha256=fo.sha256_text(case.variant),
                  controlSha256=fo.sha256_text(case.control))
    if case.absent and not error:
        return absent_result(result, case, control)
    if not error and (not case.anchor or not case.record):
        return dict(result, status="unproven", reason="missing cell coordinates")
    panel = case.host.endswith("Panel")
    if case.controlValue:
        if not control or not variant or error:
            return dict(result, status="not_probed", reason="the control has no export")
        result["cell"] = dict(path=case.anchor,
                              control=wire(nested(cell_tree(control, case), [])), probe="")
        try:
            result["shows"] = shows(ET.fromstring(control["exported_xml"]), case)
        except (ET.ParseError, Uncertain) as exc:
            return dict(result, status="unproven", reason=str(exc))
        if not witnessed(control, panel):
            return dict(result, status="unproven", reason="missing control witness")
        return dict(result, status="measured_control")
    if control:
        result["controlBodySha256"] = fo.sha256_text(control["raw_body"])
    if variant:
        result["bodySha256"] = fo.sha256_text(variant["raw_body"])
    if error:
        if isinstance(error, CallLimit):
            return dict(result, status="not_probed", reason=str(error))
        if isinstance(error, NativeError):
            return dict(result, status="native_error", stage=error.stage,
                        reasonClass=error.stage, message=str(error))
        if control and isinstance(error, scene_module().cells.Refused):
            return dict(result, status="refused", reasonClass=error.stage, message=str(error))
        return dict(result, status="unproven", reason=str(error))
    if not control or not variant:
        return dict(result, status="ambiguous", reason="no stored body")
    before, after = cell_tree(control, case), cell_tree(variant, case)
    old, new = wire(before), wire(after)
    if old == new:
        return dict(result, status="ambiguous", reason="the cell did not change")
    result["cell"] = dict(path=case.anchor, control=old, probe=new)
    diffs = [dict(path=case.anchor, control=old, probe=new)]
    try:
        left, right = ET.fromstring(control["exported_xml"]), ET.fromstring(variant["exported_xml"])
        changes = export_changes(left, right)
        result["controlShows"], result["shows"] = shows(left, case), shows(right, case)
    except Uncertain as exc:
        return dict(result, diffs=diffs, status="unproven", reason=str(exc))
    except ET.ParseError:
        return dict(result, diffs=diffs, status="ambiguous", reason="unreadable export")
    result["exportChanges"] = changes
    if not witnessed(control, panel):
        return dict(result, status="unproven", reason="missing control witness")
    if not changes:
        # The body moved and the export did not: no slot is published for it,
        # the same way a supplied value that is not stored has no diff.
        return dict(result, status="no_storage_change")
    if len(changes) > 1:
        return dict(result, diffs=diffs, status="unproven",
                    reason="more than one element differs: "
                           + ", ".join(c["path"] for c in changes[:3]))
    if (result["controlShows"] == result["shows"] or
            (changes[0]["control"], changes[0]["probe"]) != (result["controlShows"], result["shows"])):
        return dict(result, diffs=diffs, status="unproven", reason="unexpected change at " + changes[0]["path"])
    return dict(result, diffs=diffs, status="measured_export")


def measure(case, control, variant, error, noise=()):
    if case.cells:
        if case.placeOnly:
            return measure_place(case, control, variant, error)
        return measure_export(case, control, variant, error)
    result = dict(feature=case.key, hostKind=case.host, modelType=case.kind,
                  xmlTag=case.tag, label=case.label, xml=case.fragment,
                  shapeEvidence=case.evidence, inputSha256=fo.sha256_text(case.variant),
                  controlSha256=fo.sha256_text(case.control))
    if case.tag == "Events":
        result["eventBindings"] = event_bindings(case)
        result["eventNames"] = event_inputs(case, result["eventBindings"])
    if control:
        result["controlBodySha256"] = fo.sha256_text(control["raw_body"])
    if variant:
        result["bodySha256"] = fo.sha256_text(variant["raw_body"])
    if error:
        if isinstance(error, NativeError) and error.stage == "timeout":
            result["hungSide"] = error.side or ("variant" if control else "control")
        elif isinstance(error, HangGuard) and error.side:
            result["hungSide"] = error.side
        if isinstance(error, HangGuard):
            return dict(result, status="not_probed", reason=str(error), hungHost=error.host)
        if isinstance(error, CallLimit):
            return dict(result, status="not_probed", reason=str(error))
        if isinstance(error, NativeError):
            return dict(result, status="native_error", stage=error.stage,
                        reasonClass=error.stage, message=str(error))
        status = "refused" if control else "control_refused"
        return dict(result, status=status, reasonClass=reason_class(error), message=error)
    try:
        before = fo.parse_brace_ast(control["raw_body"])
        after = fo.parse_brace_ast(variant["raw_body"])
        left_root, right_root = ET.fromstring(case.control), ET.fromstring(case.variant)
        left_id, right_id = (target(root, case.host).get("id") for root in (left_root, right_root))
        supplied_node = host_node(target(right_root, case.host), case.container)
        # An export can omit the target even when its body was written.
        # Preserve the body observations independently in either direction.
        export_error = None
        try:
            result["control"] = observe(control, case)
            observation = observe(variant, case)
            result.update(observation)
            supplied = property_values(supplied_node, case.tag)
            if case.bags:
                result["propertySupplied"] = bool(supplied)
            exported = observation["xmlValues"]
            exported_node = host_node(target(ET.fromstring(variant["exported_xml"]), case.host),
                                      case.container)
            result.update(export_delta(case, supplied_node, exported_node, supplied, exported,
                                       variant["exported_xml"], control["exported_xml"]))
            if (exported and exported == result["control"]["xmlValues"] and
                    omitted_children(supplied_node, exported_node, case.tag)):
                result.update(xmlExport="omitted", omittedChild=True)
                result.pop("normalized", None)
        except Uncertain as exc:
            export_error = exc
        full = diff(before, after)
        result["noise"], whole, conflict = split_noise(full, noise, case)
        if not case.bags:
            result["outsideRecord"] = whole
        left, a = record(before, case.host, left_id)
        right, b = record(after, case.host, right_id)
        if left != right:
            raise Uncertain("record moved")
        outside = [d for d in whole if not d["path"].startswith(left)]
        ignored = {d["path"] for d in result["noise"] if d not in whole}
        positional, bags = bag_diff(a, b, host=case.host) if case.bags else (diff(a, b), [])
        changes = [d for d in positional if left + d["path"] not in ignored]
        bags = [d for d in bags if left + d["path"] not in ignored]
        # A document can sit in a region of a record or in a value compared by
        # position. Keep its bytes out of the report and publish the elements
        # that differ inside it as structures, like a document held by a bag
        # pair.
        document_region = False
        documents = []
        for change in changes:
            if not case.bags:
                break
            region = change.get("kind") == "region"
            framed = {}
            for side in ("control", "probe"):
                node = fo.parse_brace_ast(change[side])
                if region:
                    found = []
                    for i, member in enumerate(node):
                        if value_document(member):
                            found.append(member)
                            node[i] = fo.BraceString("sha256:" + fo.sha256_text(wire(member)))
                    change[side] = wire(node)
                    framed[side] = found
                    continue
                # A document compared position by position differs in the token
                # that carries it, so the change itself holds the bytes.
                value = [node] if isinstance(node, str) and node.startswith(BASE64_TOKEN) else node
                if value_document(value):
                    framed[side] = [value]
                    change[side] = wire(fo.BraceString("sha256:" + fo.sha256_text(change[side])))
            if any(framed.values()):
                document_region = True
            # One document on each side is the pair that differs. A document
            # the other side does not frame is published on its own.
            if len(framed) == 2 and all(len(found) == 1 for found in framed.values()):
                change["document"] = value_documents(framed["control"][0], framed["probe"][0])
                documents.append(dict(change["document"], label=case.label))
            elif sum(len(found) for found in framed.values()) == 1:
                side, (node,) = next((side, found) for side, found in framed.items() if found)
                header, tree = value_document(node)
                change["document"] = dict(
                    header={side: framing(header),
                            ("probe" if side == "control" else "control"): None},
                    elements=element_changes(tree if side == "control" else None,
                                             tree if side == "probe" else None))
                documents.append(dict(change["document"], label=case.label))
        result.update(outsideRecord=outside, diffs=changes)
        if documents:
            result["documents"] = documents
        if document_region:
            # The container of the range holds the same bytes: publish its
            # shape, never the document it frames.
            a, b = (scrubbed(tree) for tree in (a, b))
        if bags:
            result["bagDiffs"] = bags
        if conflict:
            paths = sorted(d["path"] for d in result["noise"])
            raise Uncertain("probe overlaps calibration noise " + ", ".join(paths))
        if export_error:
            raise export_error
        regions = [d for d in changes if d.get("kind") == "region"]
        for region in regions:
            witness = marker(case, before, after, left, region)
            if witness:
                region["marker"] = witness
        if not outside and not any(d["kind"] == "bagDocument" for d in bags):
            # Checkpoint only. A later region can require the original list
            # even from a probe that left every value unchanged. A document
            # inside a region is replaced by its digest in `a` and `b`.
            calibrated = set(noise.get("paths", []) if isinstance(noise, dict) else noise)
            result["containerNoise"] = sorted(p[len(left):] for p in calibrated if p.startswith(left))
            result["containers"] = [subtree(a)] if a == b else [subtree(a), subtree(b)]
        if case.redact:
            for change in (*changes, *bags, *outside):
                for side in ("control", "probe"):
                    if isinstance(change.get(side), str):
                        change[side] = redact_reference(change[side], case.redact[0])
            if "containers" in result:
                result["containers"] = [redact_reference(text, case.redact[0])
                                        for text in result["containers"]]
        if ((changes or bags or outside) and result.get("xmlExport") == "omitted"
                and result.get("propertySupplied", True)):
            result["exportOmitted"] = True
        if any("kind" in d for d in changes + outside):
            return dict(result, status="region")
        if outside:
            raise Uncertain("changes outside record")
    except Uncertain as exc:
        return dict(result, status="ambiguous", reason=str(exc))
    return dict(result, status="measured" if changes or bags else "no_storage_change")


def common_container(rows):
    """Descend through the sole varying member shared by all probes."""
    if not rows or not all(r.get("containers") for r in rows):
        return {}
    ignored = {p for r in rows for p in r.get("containerNoise", [])}

    def masked(value, path=""):
        if path in ignored:
            return ""
        if isinstance(value, list):
            return [masked(x, f"{path}[{i}]") for i, x in enumerate(value)]
        return value

    def tree(raw):
        node = fo.parse_brace_ast(raw)
        return masked(node) if ignored else node

    controls = {subtree(tree(r["containers"][0])) for r in rows}
    if len(controls) != 1:
        return {}
    base = fo.parse_brace_ast(controls.pop())
    probes = {r["label"]: tree(r["containers"][-1]) for r in rows}
    path = ""
    while isinstance(base, list) and all(isinstance(v, list) and len(v) == len(base)
                                         for v in probes.values()):
        changed = [i for i, x in enumerate(base) if any(v[i] != x for v in probes.values())]
        if len(changed) != 1:
            break
        i, = changed
        if not isinstance(base[i], list) and not any(isinstance(v[i], list) for v in probes.values()):
            break
        path += f"[{i}]"
        base = base[i]
        probes = {k: v[i] for k, v in probes.items()}
    if not path or any(p.startswith(path) for p in ignored):
        return {}
    return dict(containerSlot=path, containerControl=subtree(base),
                containerValues={k: subtree(v) for k, v in probes.items()})


def xml_shape(row):
    fragment = row.get("xml", "")
    # Preserve structure and declared value types, discard literal content.
    shape = re.sub(r">[^<]*<", "><", fragment)
    shape = re.sub(r'(?<!xsi:type)="[^"]*"', '=""', shape)
    return row["xmlTag"], row.get("controlSha256"), shape


SUCCESSFUL = ("measured", "measured_export", "measured_place", "region", "no_storage_change")
CHILD_KINDS = ("ContextMenu", "ExtendedTooltip", "AutoCommandBar", "Addition", "Table")


def classify_refusal(row, domain):
    if (row.get("reasonClass") == "XDTO mismatch" and row["status"] == "refused"
            and any(r["status"] in SUCCESSFUL and xml_shape(r) == xml_shape(row) for r in domain)):
        return dict(row, reasonClass="bad value")
    return row


def dropped_check_state(row):
    return (row["feature"] == "ValueListItem.checkState" and row["hostKind"] == "MobileCommandBarForm"
            and row["status"] == "no_storage_change")


def reciprocal_command_types(rows):
    """Type is required. Each literal must be the other's exact control."""
    if (len(rows) != 2 or {r["label"] for r in rows} != {"enum_Auto", "enum_Added"}
            or not all(r["feature"] == "FormCommandInterfaceItem.type" and r["xmlTag"] == "Type"
                       and r["status"] == "measured" and not r.get("bagDiffs")
                       and len(r["diffs"]) == 1 for r in rows)):
        return False
    a, b = rows
    change, = a["diffs"]
    return (a["controlSha256"] == b["inputSha256"] and b["controlSha256"] == a["inputSha256"]
            and b["diffs"] == [dict(path=change["path"], control=change["probe"], probe=change["control"])])


def export_summary(result, rows):
    """A record whose value was written into the body and read back from the export."""
    result["exportChanges"] = {r["label"]: r.get("exportChanges", []) for r in rows
                               if "exportChanges" in r}
    controls = [r for r in rows if r["status"] == "measured_control"]
    answers = {}
    for row in rows:
        if "shows" not in row:
            continue
        cell = row["cell"]
        for token, literal in ((cell["control"], row.get("controlShows", row["shows"])),
                               (cell["probe"], row["shows"])):
            if token and answers.setdefault((row["cellPath"], token), literal) != literal:
                return dict(result, status="ambiguous", reason="conflicting exports for " + token)
    for row in rows:
        if row["status"] == "refused" and (row["cellPath"], row["label"].split(":")[-1]) in answers:
            return dict(result, status="ambiguous", reason="conflicting refusal for " + row["label"])
    if controls:
        # The control's own value is not a slot: it is what the export shows
        # for a record the platform itself wrote. Two forms holding the same
        # cell must hold the same value there, or the cell is not one place.
        wires = {}
        for r in controls:
            seen = wires.setdefault(r["cellPath"], {r["cell"]["control"]: r.get("shows", "")})
            seen.setdefault(r["cell"]["control"], r.get("shows", ""))
        mixed = sorted(path for path, seen in wires.items() if len(seen) > 1)
        if mixed:
            return dict(result, status="ambiguous",
                        reason="the control holds different values at " + ", ".join(mixed))
        result["controlValues"] = {path: {"value": next(iter(seen)),
                                          "shows": next(iter(seen.values()))}
                                   for path, seen in wires.items()}
    places = [r for r in rows if r["status"] == "measured_place"]
    if len(places) == len(rows):
        return dict(result, status="measured_place",
                    slotPaths=[r["cellPath"] for r in places])
    if all(r["status"] == "absent" for r in rows):
        return dict(result, status="absent", reason=rows[0]["reason"])
    if any(r["status"] == "absent" for r in rows):
        return dict(result, status="ambiguous", reason="inconsistent cell presence")
    failures = [r for r in rows if r["status"] in ("native_error", "refused", "control_refused",
                                                   "not_probed")]
    answered = any(r["status"] == "measured_export" for r in rows)
    if controls and answered and failures and all(r["status"] == "refused" for r in failures):
        # The platform refuses a value outside the range of the cell; the other
        # values keep their answers.
        result["refusedValues"] = {r["label"]: r.get("reasonClass", "other") for r in failures}
        rows = [r for r in rows if r not in failures]
        failures = []
    if failures:
        return dict(result, status=failures[0]["status"],
                    message=sorted({r.get("message", "") for r in failures}),
                    reasonClass=sorted({r.get("reasonClass", "other") for r in failures}))
    broken = [r for r in rows if r["status"] == "unproven"]
    if broken:
        return dict(result, status="unproven", reason=broken[0]["reason"])
    ambiguous = [r for r in rows if r["status"] == "ambiguous"]
    if ambiguous:
        return dict(result, status="ambiguous", reason=ambiguous[0]["reason"])
    control, values = {}, {}
    for row in rows:
        for change in row.get("diffs", []):
            control.setdefault(change["path"], change["control"])
            values.setdefault(change["path"], {})[row["label"]] = change["probe"]
    result["controlWireByPath"] = control
    result["wireValuesByPath"] = values
    result["slotPaths"] = sorted(values)
    baseline = {(r["label"].split(":")[0], r["cellPath"], r["cell"]["control"], r["shows"])
                for r in controls}
    result["observedDefaults"] = sorted(
        r["label"] for r in rows if r["status"] == "no_storage_change" and r["shows"] and
        (r["label"].split(":")[0], r["cellPath"], r["cell"]["control"], r["shows"]) in baseline)
    if not values:
        return dict(result, status="no_storage_change", reason="accepted, not exported in this host")
    return dict(result, status="measured_export", summary="measured_slot")


def summarize(rows):
    first = rows[0]
    rows = [classify_refusal(r, rows) for r in rows]
    result = {k: first[k] for k in ("hostKind", "modelType", "xmlTag", "feature")}
    result["probes"] = {r["label"]: {k: v for k, v in r.items() if k not in ("containers", "containerNoise")}
                        for r in rows}
    if first.get("exportProbe"):
        return export_summary(result, rows)
    if first["hostKind"] in ADOPTED:
        messages = {r["label"]: r["message"] for r in rows if r.get("message")}
        if messages:
            result["diagnostics"] = messages
    result["shapeEvidence"] = first.get("shapeEvidence", "repository")
    result["outsideRecord"] = {r["label"]: r["outsideRecord"] for r in rows if r.get("outsideRecord")}
    result["normalized"] = {k: v for r in rows for k, v in r.get("normalized", {}).items()}
    if documents := [d for r in rows for d in r.get("documents", ())]:
        # A document a region frames: the elements that differ, as structures.
        result["documents"] = documents
    accepted = [r for r in rows if not r.get("normalized") and r["status"] in SUCCESSFUL]
    if first["feature"] == "DynamicListExtInfo.listSettings":
        settings = scene_module().settings
        if conflict := settings.list_conflict(rows):
            return dict(result, status="ambiguous", reason=conflict)
        # Removing every part proves presence, never the cause of one key.
        accepted = [r for r in accepted if r["label"] != settings.LIST_EMPTY]
        for row in rows:
            if row["label"] == settings.LIST_EMPTY and row["status"] in SUCCESSFUL:
                result["emptyListKeys"] = sorted(d["bagKey"] for d in row["bagDiffs"])
        if "emptyListKeys" in result and len(rows) == 1:
            return dict(result, status="unproven", reason="no individual list part")
    trials = [v for r in rows for v in r.get("attempts", [r])]
    result["shapesTried"] = sorted({v["xmlTag"] for v in trials})
    if first["xmlTag"] == "Events":
        names = sorted({n for r in rows for n in r.get("eventNames", ())})
        result["eventNamesTried"] = names
        if first["hostKind"] not in HOST_EVENTS:
            result["reason"] = "event names tried: " + ", ".join(names)
        if any(r.get("exportReordered") for r in rows):
            result["exportReordered"] = True
    for field in ("repetitionCount", "typeChanges", "hungSide"):
        if details := {r["label"]: r[field] for r in rows if field in r}:
            result[field] = details
    if all(map(dropped_check_state, rows)) and all(t["status"] == "no_storage_change" for t in trials):
        return dict(result, status="no_storage_change", reason="accepted, not stored in this host")
    if first["label"].startswith("enum_") and all(r["status"] in ("refused", "not_probed") for r in rows):
        for key in ("message", "reasonClass"):
            if details := sorted({r[key] for r in [*rows, *trials] if r.get(key)}):
                result[key] = details
    if (first["label"].startswith("enum_")
            and any(r["status"] == "refused" for r in rows)
            and all(r["status"] == "refused" or
                    (r["status"] == "no_storage_change" and r.get("xmlExport") == "omitted") for r in rows)):
        return dict(result, status="not_probed", reason="no accepted XML shape")
    incomplete = sorted(r["label"] for r in rows if r["status"] in
                        ("native_error", "control_refused", "refused", "not_probed"))
    if incomplete and accepted:
        result["incomplete"] = incomplete
    if any(r.get("exportOmitted") or (r.get("diffs") and r.get("xmlExport") == "omitted"
                                      and r.get("propertySupplied", True))
           for r in rows):
        result["exportOmitted"] = result["noRoundTrip"] = True
    # A singleton handler trial already compares two distinct handler values.
    handler_measured = first["feature"] == EVENT_HANDLER and any(
        r["status"] == "measured" and len(r.get("eventNames", ())) == 1 for r in accepted)
    for status in ("native_error", "control_refused", "refused"):
        failures = [r for r in rows if r["status"] == status]
        if status != "refused" and (handler_measured or len({r["label"] for r in accepted}) >= 2):
            continue
        if failures and (status != "refused" or len(failures) == len(rows)):
            return dict(result, status=status, message=sorted({r["message"] for r in failures}),
                        reasonClass=sorted({r["reasonClass"] for r in failures}))
    for row in rows:
        if row["status"] == "ambiguous":
            return dict(result, status="ambiguous", reason=row["reason"])
    if all(r["status"] == "not_probed" for r in rows):
        if "hungHost" in first:
            result["hungHost"] = first["hungHost"]
        return dict(result, status="not_probed", reason=first["reason"])

    # Before is itself a probe against Override. Use its observed output as
    # the common baseline, including the wires at calibrated paths.
    call_type = first["hostKind"] in ADOPTED and first["xmlTag"] == "@callType"
    if call_type and len(accepted) > 1:
        accepted = [dict(r, controlSha256=r["inputSha256"], diffs=[], containers=r["containers"][-1:],
                         noise=[dict(d, control=d["probe"]) for d in r.get("noise", [])])
                    if r["label"] == "enum_Before" else r for r in accepted]
    # An encoded value need not spell the literal. A stable control and
    # distinct wires across probes make discarding that path unsafe.
    by_path = {}
    for row in accepted:
        for change in row.get("noise", []):
            by_path.setdefault(change["path"], []).append(change)
    for path, edits in by_path.items():
        if len({d["control"] for d in edits}) == 1 and len({d["probe"] for d in edits}) > 1:
            return dict(result, status="ambiguous", reason="varying probe on calibration noise " + path)
    shapes = {(r["xmlTag"], r.get("controlSha256")) for r in accepted}
    # Different singleton names require the same handler transition.
    if len(shapes) > 1 and not all(
            r["feature"] == EVENT_HANDLER and len(r.get("eventNames", [])) == 1 and
            r.get("eventBindings") == [[[r["eventNames"][0], h]] for h in ("HandleA", "HandleB")]
            for r in accepted):
        if not reciprocal_command_types(accepted):
            return dict(result, status="ambiguous", reason="different shapes or controls")
        # Map both literals relative to Auto, keeping both original pairs in probes.
        added, auto = sorted(accepted, key=lambda r: r["label"])
        accepted = [added, dict(auto, diffs=[])]
    if accepted:
        result["xmlTag"] = accepted[0]["xmlTag"]
    control, values, markers = {}, {}, {}
    bag_control, bag_values = {}, {}
    changed = {r["label"] for r in accepted if r.get("diffs")}
    for row in accepted:
        for change in row.get("diffs", []):
            if "kind" in change:
                token = change.get("marker")
                if token:
                    markers.setdefault(token["path"], {})[row["label"]] = token["probe"]
                continue
            path = change["path"]
            if control.setdefault(path, change["control"]) != change["control"]:
                return dict(result, status="ambiguous", reason="inconsistent control wires")
            values.setdefault(path, {})[row["label"]] = change["probe"]
        for change in row.get("bagDiffs", []):
            key = bag_key(change)
            if bag_control.setdefault(key, change["control"]) != change["control"]:
                return dict(result, status="ambiguous", reason="inconsistent bag wires " + key)
            bag_values.setdefault(key, {})[row["label"]] = change
    if first["feature"] in scene_module().settings.ATTRIBUTES and accepted:
        if (len(bag_values) != 1 or any(set(mapping) != {"first", "second"} or
                                        mapping["first"] == mapping["second"]
                                        for mapping in bag_values.values())):
            return dict(result, status="unproven", reason="need two distinct stored settings values")
    for path, tokens in markers.items():
        if tokens.keys() == changed and len(set(tokens.values())) >= 2 and path not in values:
            control[path], values[path] = "<absent>", tokens

    storage_changed = any(r.get("diffs") or r.get("bagDiffs") for r in rows)
    status = "no_storage_change"
    if any(r["status"] == "region" for r in accepted):
        status = "region"
        if not result["outsideRecord"]:
            result.update(common_container(accepted))
            if "eventNamesTried" in result and "containerValues" in result:
                # An archived removal can leave only the empty list.
                result["containerValues"] = {
                    label: value for label, value in result["containerValues"].items()
                    if value != "{0,1,0}" and value != result["containerControl"]}
            if "containerSlot" in result:
                status = result["summary"] = "measured_container"
    elif result["outsideRecord"]:
        return dict(result, status="ambiguous", reason="changes outside record")
    elif bag_values and not values:
        status = result["summary"] = "measured_bag"
    elif values:
        status = "multi_slot" if len(values) + len(bag_values) > 1 else "measured"
        result["summary"] = "measured_slot"
    elif result["normalized"] and (not accepted or storage_changed):
        status = "normalized"
    elif not accepted:
        status = "ambiguous"
        result["reason"] = "no unchanged input literal"
    elif storage_changed:
        return dict(result, status="ambiguous", reason="unmapped storage changes")
    elif len(accepted) == len(rows) and all(r.get("xmlExport") == "omitted" for r in accepted):
        status = "shape_unproven"

    # Omission needs independent evidence that this property is stored.
    omitted = sorted(r["label"] for r in accepted if r["status"] == "no_storage_change"
                     and r["xmlExport"] == "omitted")
    result["omittedLiterals"] = omitted
    defaults = omitted if ((values or bag_values or "containerSlot" in result) and
                           first["xmlTag"] != "Events" and first["feature"] != EVENT_NAME and
                           first["modelType"] not in ("Picture", "LocalStringMapEntry")) else []
    if first["modelType"] in ("boolean", "Boolean"):
        result["xorByPath"] = {
            path: {label: int(control[path]) ^ int(token) for label, token in mapping.items()}
            for path, mapping in values.items()
            if control[path].isdigit() and all(v.isdigit() for v in mapping.values())
        }
    if first["label"].startswith("enum_"):
        result["enumMap"] = {
            row["label"][5:]: {path: mapping.get(row["label"], control[path])
                               for path, mapping in values.items()}
            for row in accepted if row["status"] == "measured" or row["label"] in defaults
            or row.get("xmlExport") == "present"
        }
        if call_type and status in ("measured_container", "region"):
            # After can move a handler into a second binding. A scalar code
            # from the primary slot alone would incorrectly map it to Before.
            result["enumMap"] = {label[5:]: {result["containerSlot"]: body}
                                 for label, body in result.get("containerValues", {}).items()}
        # A pair that moved stores the literal just as a slot does, so the map
        # keeps the whole domain of an enum the platform keeps in a bag.
        for key, mapping in bag_values.items():
            if all(change["kind"] == "bag" for change in mapping.values()):
                for literal, wires in result["enumMap"].items():
                    change = mapping.get("enum_" + literal)
                    wires[key] = change["probe"] if change else bag_control[key]
    paths_key = "regionPaths" if status in ("region", "measured_container") else "slotPaths"
    result[paths_key] = sorted(values)
    result.update(status=status, controlWireByPath=control,
                  wireValuesByPath=values, observedDefaults=defaults)
    if bag_values:
        # A bag member is a coordinate of its own: the bag and the pair key,
        # so an inserted pair never moves another member's report.
        result["bagPaths"] = sorted(bag_values)
        result["bagControlByKey"] = bag_control
        result["bagValuesByKey"] = bag_values
        # The number -> property table the reader needs, built only from a key
        # whose pair actually moved in a measured probe. A pure reordering
        # names no property, so it stays out of it.
        result["bagKeyFeatures"] = {
            key: first["feature"] for key, mapping in bag_values.items()
            if any(change["kind"] != "bagOrder" for change in mapping.values())}
    if status == "multi_slot" or (status == "measured" and first["modelType"] in CHILD_KINDS):
        roles = slot_roles(result, accepted)
        result["slotRoles"] = roles
        result["slotPaths"] = [p for p in result["slotPaths"] if roles[p] != "child_identity"]
        if not result["slotPaths"] and not bag_values:
            result.pop("summary")
            result["status"] = "child_identity"
    return result


def slot_roles(record, rows):
    wires = record["wireValuesByPath"]
    roles = dict.fromkeys(wires, "unclassified")
    kind = record["modelType"]
    if kind in ("Color", "Shortcut"):
        return dict.fromkeys(wires, "compound")
    if kind in CHILD_KINDS:
        identities = {}
        for row in rows:
            child = ET.fromstring(row["xml"])
            if not child.get("name") or not child.get("id"):
                return roles
            identities[row["label"]] = {child.get("id"), wire(fo.BraceString(child.get("name")))}
        for path, mapping in wires.items():
            if all(value in identities[label] for label, value in mapping.items()):
                roles[path] = "child_identity"
    elif record["feature"] == "FormField.editMode" and len(wires) == 2:
        # The newer encoding can distinguish Auto. The compatibility value
        # mirrors the exported EditMode for every input including Auto.
        domain = record.get("enumMap", {})
        if "Auto" in domain and "EnterOnInput" in domain:
            distinct = [p for p in wires if domain["Auto"][p] != domain["EnterOnInput"][p]]
            if len(distinct) == 1 and all(len(set(v.values())) == 1 for k, v in domain.items() if k != "Auto"):
                return {p: "primary" if p in distinct else "mirror" for p in wires}
    elif record["feature"] == "FormItem.id":
        depth = min(p.count("[") for p in wires)
        primary = [p for p in wires if p.count("[") == depth]
        if len(primary) == 1 and all(m == wires[primary[0]] for m in wires.values()):
            return {p: "primary" if p in primary else "mirror" for p in wires}
    return roles


MARKER = ".managed-form-oracle"
SIGNATURE = b"managed-form-oracle-v1\n"


def space(path, minimum):
    if shutil.disk_usage(path).free < minimum * 2**30:
        raise OSError("insufficient free space for form measurements")


def prepare(path, minimum, *, create=True):
    if path.is_symlink():
        raise ValueError("work directory must be local")
    if create:
        path.mkdir(parents=True, exist_ok=True)
    if not path.is_dir():
        raise ValueError("missing work directory")
    space(path, minimum)
    marker = path / MARKER
    if create and not any(path.iterdir()):
        with marker.open("xb") as stream:
            stream.write(SIGNATURE)
    if marker.is_symlink() or not marker.is_file() or marker.read_bytes() != SIGNATURE:
        raise ValueError("unmarked work directory")


def reason_class(text):
    for pattern, reason in (
        (r"несоответствие свойства и элемента данных XDTO", "XDTO mismatch"),
        (r"unknown (?:property|element|attribute)|unexpected element|неизвестн\w* (?:свойство|элемент)|свойство не обнаружено", "unknown property"),
        (r"unresolved|reference not found|cannot resolve|не найдена ссылка|неизвестная ссылка|неверный путь к полю", "unresolved reference"),
        (r"invalid|bad value|недопустим|неверное значение|ошибка преобразования|"
         r"лексического значения|не соответству\w* простому типу|does not match (?:a |the )?simple type", "bad value"),
    ):
        if re.search(pattern, text, re.I):
            return reason
    return "other"


def diagnostic(text, root=None, *, multiline=False):
    text = re.sub(r"(?im)^(?:[^\r\n]*?\[INFO\])?[ \t]*(?:(?:user|host|computer|machine)[ _-]*name|"
                  r"user|host|computer|machine|(?:имя )?(?:пользовател[ья]|компьютера?|хоста?))"
                  r"[ \t]*[:=][^\r\n]*(?:\r?\n|$)", "", text)
    start = r"(?i)(?:\bfile:(?=/|[a-z]:)/{0,3}(?:[a-z]:)?|(?<!\w)[a-z]:[\\/]|\\\\|(?<![\w:/])/)"
    # A path with a known extension is a token of its own. A path without one
    # ends at a position (`:7`), a colon and a space, or a quote, a line break
    # or the end of the line. Only a path that holds a space goes that far:
    # the words after a directory are never read as part of its last name.
    end = (r"""(?:[^:\r\n"'<>]*?\.(?:xml|bsl|1cd|cfe?|exe|log)\b(?![\\/])"""
           r"""|[^:\r\n"'<>]*?(?=:\s|:\d)"""
           r"""|(?=[^:\r\n"'<>]* )(?:[^:\r\n"'<>\\/]*[\\/])*[^:\r\n"'<>\\/ ]+(?=[\r\n"'<>]|$))""")
    text = re.sub(start + end, "<path>", text)
    if root:
        text = re.sub(re.escape(str(root)), "<path>", text, flags=re.I)
    # Whatever is left of a path without an extension: the run up to the first
    # space, quote or bracket, so the words after the path stay as they are.
    text = re.sub(start + r"""[^\s"'<>]*""", "<path>", text)
    for key in ("USERNAME", "USER", "COMPUTERNAME", "HOSTNAME", "USERDOMAIN"):
        if os.environ.get(key):
            text = re.sub(re.escape(os.environ[key]), "<private>", text, flags=re.I)
    text = re.sub(r"(?im)^(?:[^\r\n]*?\[INFO\])?[ \t]*<private>[ \t]*(?:\r?\n|$)", "", text)
    if multiline:
        return text
    return " | ".join(line.strip() for line in text.splitlines() if line.strip())


def error_entries(text):
    """Keep continuation lines with their entry, even across a path or URI."""
    parts = re.split(r"(?im)^(?=[^\r\n]*?\[(?:WARN|INFO|ERROR|FATAL)\])", text)
    entries = []
    for part in parts:
        level = re.search(r"(?i)\[(WARN|INFO|ERROR|FATAL)\]", part)
        if level and level[1].upper() in ("WARN", "INFO"):
            continue
        if part.strip():
            entries.extend(re.split(r"(?im)\n(?=[^\n]*CommonForms[\\/]\w+[\\/]Ext[\\/]Form\.xml)",
                                    part.strip()) if not level else [part.strip()])
    unique = []
    for entry in entries:
        body = re.split(r"(?i)\[ERROR\]\s*", entry, maxsplit=1)[-1]
        summary = re.match(r"Импорт конфигурации из XML заверш[её]н с ошибкой", body, re.I)
        if summary and any(re.split(r"(?i)\[ERROR\]\s*", e, maxsplit=1)[-1] in body for e in unique):
            continue
        if entry not in unique:
            unique.append(entry)
    return unique


def crashed(code, message):
    if not code or re.search(r"\[ERROR\]\s*[^\s\ufffd]", message, re.I):
        return False
    return (code < 0 or code >= 2**31 or not message or
            bool(re.search(r"unexpected termination|crash", message, re.I)))


def import_failure(code, message, full=None):
    if crashed(code, message) or (reason_class(message) == "other" and not re.search(
            r"XDTO|simple type|xml (?:error|parse)|элемент|свойств|недопустим|неверное значение|"
            r"не найдена ссылка|ошибка (?:разбора|чтения|преобразования)", message, re.I)):
        raise NativeError("import", full or message or f"exit {code}")
    return full or message


def export_suspects(message, pending, cases):
    words = re.findall(r"\w+", message.casefold())
    adjacent = set(zip(words, words[1:]))
    scores = {}
    for name in pending:
        if case := cases.get(name):
            host = case.host.casefold()
            terms = {case.kind.casefold(), case.tag.lstrip("@").casefold(), case.key.split(".")[-1].casefold()}
            phrase = any((host, term) in adjacent for term in terms)
            scores[name] = (phrase, host in words, len(terms.intersection(words)))
    best = max(scores.values(), default=(False, False, 0))
    return {n for n, score in scores.items() if any(best) and score == best}


def suspects(entry, forms, form_types):
    named = re.findall(r"CommonForms[\\/](\w+)[\\/]Ext[\\/]Form\.xml", entry, re.I)
    if named:
        return forms.keys() & set(named)
    tokens = re.findall(r"""['"]([^'"\r\n]+)['"]""", entry)
    tokens.extend(re.findall(r"(?:путь к полю\s*-\s*|unresolved reference\s+)([\w.]+)", entry, re.I))
    for token in tokens:
        pattern = r"""(?:>|["'])""" + re.escape(token) + r"""(?:<|["'])"""
        hits = {name for name, xml in forms.items() if re.search(pattern, xml)}
        if hits:
            typed = {n for n in hits if n in form_types and
                     re.search(r"\b" + re.escape(form_types[n]) + r"\b", entry)}
            return typed or hits
    return set()


def option_metadata(src, version):
    def uid(key):
        return uuid.uuid5(uuid.NAMESPACE_URL, "form-oracle/" + key)

    def write(kind, name, props, internal=""):
        folder = src / (kind + "s")
        folder.mkdir(exist_ok=True)
        xml = (f'<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="{version}" '
               'xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" xmlns:v8="http://v8.1c.ru/8.1/data/core" '
               'xmlns:xs="http://www.w3.org/2001/XMLSchema">'
               f'<{kind} uuid="{uid(name)}">{internal}<Properties><Name>{name}</Name>'
               f'{props}</Properties></{kind}></MetaDataObject>')
        (folder / (name + ".xml")).write_text(xml, encoding="utf-8-sig")
        return f"<{kind}>{name}</{kind}>"

    types = "".join(
        f'<xr:GeneratedType name="Constant{category}.Flag" category="{category}">'
        f'<xr:TypeId>{uid(category + "Type")}</xr:TypeId>'
        f'<xr:ValueId>{uid(category + "Value")}</xr:ValueId></xr:GeneratedType>'
        for category in ("Manager", "ValueManager", "ValueKey"))
    flag = write("Constant", "Flag", "<Type><v8:Type>xs:boolean</v8:Type></Type>",
                 f"<InternalInfo>{types}</InternalInfo>")
    return "".join(write("FunctionalOption", name,
                         "<Location>Constant.Flag</Location><PrivilegedGetMode>true</PrivilegedGetMode><Content/>")
                   for name in ("OptionA", "OptionB")) + flag


class CallLimit(RuntimeError):
    """A pilot must stop before launching another child."""


class VerificationLimit(RuntimeError):
    """Stop at a batch boundary and keep completed comparisons."""


class HangGuard(CallLimit):
    def __init__(self, host, side=None):
        self.host = host
        self.side = side
        super().__init__("hang guard")


def guard_key(key, host):
    return key, HOST_GROUP.get(host, host)


class NativeError(RuntimeError):
    def __init__(self, stage, detail, side=None):
        self.stage = stage
        self.side = side
        super().__init__(f"{stage}: {detail}")


def remove_scratch(path, limit):
    """A native helper can keep inherited file handles open after ibcmd exits."""
    deadline = None
    while True:
        try:
            shutil.rmtree(path)
            return
        except OSError as exc:
            if isinstance(exc, FileNotFoundError) and not path.exists():
                return
            if isinstance(exc, PermissionError) or getattr(exc, "winerror", None) in (32, 33, 145):
                now = time.monotonic()
                if deadline is None:
                    deadline = now + limit
                if now < deadline:
                    time.sleep(min(0.5, deadline - now))
                    continue
            print(f"warning: could not remove {path}: {exc}", file=sys.stderr)
            return deadline is not None and now >= deadline


class Native(fo.IbcmdBatchSession):
    """Reuse phase 0 configuration writing, but own the scratch root and calls."""

    def __init__(self, profile, work, minimum, timeout):
        self.profile = profile
        self.executable = [profile.ibcmd_path] if profile else []
        self.template_dir = ROOT / "tests/fixtures/file-infobase/default-button-xml"
        self.root = Path(tempfile.mkdtemp(dir=work.absolute(), prefix="native-"))
        self.minimum = minimum
        self.timeout = timeout
        self.calls = 0
        self.limit = None
        self.exhausted = False
        self.seconds = 0.0
        self.timeouts = 0
        self.timeout_seconds = 0.0
        self.recovery_deadline = None
        self.initialized = False
        self.noise = {}
        self.crashes = 0
        self.evidence = self.counter = None
        self.form_types = {}
        self.form_cases = {}
        self.hangs = {}
        self.accepted_features = set()
        self.screened = set()
        self.screen_timeouts = {}
        self.trials = {}
        self.export_failures = set()
        self.archive = None
        self.cleanup_limit = 60
        self.scene = None
        self.base_names = set()

    def remove(self, path):
        if remove_scratch(path, self.cleanup_limit):
            self.cleanup_limit = 1

    def close(self):
        self.remove(self.root)

    def run_attempt(self, forms):
        directory = Path(tempfile.mkdtemp(dir=self.root))
        try:
            return self.attempt(directory, forms)
        finally:
            self.remove(directory)

    def meter(self, path, maximum=None):
        self.counter = path
        guards = path.with_name("isolation.json")
        if guards.exists():
            state = read(guards)
            self.hangs = {(g["feature"], g["group"]): g for g in state["guards"]}
            self.export_failures = set(state["exports"])
            self.accepted_features = set(state.get("accepted", []))
            self.screened = {tuple(pair) for pair in state.get("screened", [])}
            self.screen_timeouts = state.get("screenTimeouts", {})
            self.trials = state.get("trials", {})
        self.previous = read(path) if path.exists() else 0
        if maximum is not None:
            self.limit = maximum - self.previous
        elif not path.exists():
            save(path, 0)

    def retry_timeouts(self, pairs=None):
        reset = self.hangs.keys() if pairs is None else self.hangs.keys() & pairs
        self.trials = {name: trial for name, trial in self.trials.items()
                       if tuple(trial["pair"]) not in reset}
        self.screened.difference_update(reset)
        if pairs is None:
            self.hangs.clear()
            self.screen_timeouts.clear()
        else:
            for pair in reset:
                self.screen_timeouts.pop(self.hangs.pop(pair)["case"], None)
        self.save_isolation()

    def save_isolation(self):
        # Isolation can succeed just before an interrupted health check.
        if self.counter:
            save(self.counter.with_name("isolation.json"),
                 dict(timeouts=sorted((k, g, h["hostKind"]) for (k, g), h in self.hangs.items()),
                      guards=[self.hangs[k] for k in sorted(self.hangs)],
                      exports=sorted(self.export_failures), accepted=sorted(self.accepted_features),
                      trials=self.trials, screened=sorted(self.screened), screenTimeouts=self.screen_timeouts))

    def reset(self):
        self.initialized = False
        for sub in ("db", "data"):
            path = self.root / sub
            try:
                shutil.rmtree(path)
            except FileNotFoundError:
                if path.exists():
                    raise

    def reset_after_timeout(self):
        # Windows can deny deletion while database handles are closing.
        deadline = self.recovery_deadline or time.monotonic() + 10
        while True:
            try:
                self.reset()
                return
            except OSError as exc:
                remaining = deadline - time.monotonic()
                if remaining <= 0:
                    raise RuntimeError("native environment failure: database still busy") from exc
                time.sleep(min(0.1, remaining))

    def check_budget(self):
        if self.limit is not None and self.calls >= self.limit:
            if self.counter:
                raise VerificationLimit("verification exceeds collection call count")
            self.exhausted = True
            raise CallLimit("native call budget exhausted")

    def launch(self, cmd):
        # File-backed streams keep diagnostics without a blocking pipe drain
        # if another process has inherited a handle from the killed child.
        with tempfile.TemporaryFile("w+", dir=self.root, errors="replace") as stdout, \
                tempfile.TemporaryFile("w+", dir=self.root, errors="replace") as stderr:
            # The 8.5.4 licence manager inherits cwd and can outlive the session.
            child = subprocess.Popen(cmd, cwd=self.root.parent, stdin=subprocess.DEVNULL,
                                     stdout=stdout, stderr=stderr,
                                     env=dict(os.environ, TEMP=str(self.root), TMP=str(self.root)),
                                     creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
            expired = None
            try:
                child.wait(timeout=self.timeout)
            except subprocess.TimeoutExpired as exc:
                expired = exc
            finally:
                if child.returncode is None:
                    self.recovery_deadline = time.monotonic() + 10
                    child.kill()
                    try:
                        child.wait(timeout=max(0, self.recovery_deadline - time.monotonic()))
                    except subprocess.TimeoutExpired as exc:
                        raise RuntimeError("native environment failure: child did not exit") from exc
            stdout.seek(0)
            stderr.seek(0)
            if expired:
                expired.output, expired.stderr = stdout.read(), stderr.read()
                raise expired
            return subprocess.CompletedProcess(cmd, child.returncode, stdout.read(), stderr.read())

    def invoke(self, command, *args):
        self.check_budget()
        space(self.root, self.minimum)
        self.calls += 1
        if self.counter:
            save(self.counter, self.previous + self.calls)
        cmd = [*self.executable, "infobase", *command,
               "--db-path", self.root / "db", "--data", self.root / "data", *args]
        self.recovery_deadline = None
        started = time.monotonic()
        result = None
        try:
            result = self.launch(cmd)
            message = "\n".join(error_entries(result.stderr + "\n" + result.stdout))
            if crashed(result.returncode, message):
                self.crashes += 1
            else:
                self.crashes = 0
            return result
        except subprocess.TimeoutExpired as exc:
            self.crashes += 1
            result = exc
            raise
        finally:
            elapsed = time.monotonic() - started
            self.seconds += elapsed
            if isinstance(result, subprocess.TimeoutExpired):
                self.timeouts += 1
                self.timeout_seconds += elapsed
            if (self.evidence or self.archive) and result is not None:
                def output(data):
                    return data.decode(errors="replace") if isinstance(data, bytes) else data or ""
                trace = dict(command=command, seconds=elapsed, exit=getattr(result, "returncode", "timeout"),
                             stdout=output(result.stdout), stderr=output(result.stderr))
                if self.archive:
                    self.archive.index("call", self.previous + self.calls, self.archive.put(trace))
                if self.evidence:
                    save(self.evidence / f"call-{self.calls:05}.json", trace)

    def _write_config_tree(self, src_dir, forms):
        super()._write_config_tree(src_dir, forms)
        # Keep the second language in controls as well as multilingual variants.
        languages = src_dir / "Languages"
        english = (languages / "English.xml").read_text(encoding="utf-8-sig")
        uid = uuid.uuid5(uuid.NAMESPACE_URL, "form-oracle/German")
        german = re.sub(r'uuid="[^"]+"', f'uuid="{uid}"', english)
        (languages / "German.xml").write_text(
            german.replace(">English<", ">German<").replace(">en<", ">de<"), encoding="utf-8-sig")
        config = src_dir / "Configuration.xml"
        xml = config.read_text(encoding="utf-8-sig")
        xml = xml.replace("<ChildObjects>", "<ChildObjects><Language>German</Language>")
        if any("<FunctionalOptions" in body for _, body in forms.values()):
            refs = option_metadata(src_dir, self.profile.xml_version)
            xml = xml.replace("</ChildObjects>", refs + "</ChildObjects>")
        config.write_text(xml, encoding="utf-8-sig")
        if self.scene and self.scene != "extension":
            scene_module().write_metadata(src_dir, self.profile.xml_version, self.scene)

    def attempt(self, directory, forms):
        src, cf, export = directory / "src", directory / "out.cf", directory / "export"
        named = {name: (str(uuid.uuid5(uuid.NAMESPACE_URL, "form-oracle/" + name)), xml)
                 for name, xml in forms.items()}
        if self.evidence:
            save(self.evidence / f"input-{self.calls + 1:05}.json", forms)
        if self.archive:
            start = self.previous + self.calls + 1
            attempt = self.archive.directory / f"attempt-{start:08}-{uuid.uuid4().hex}.json"
            entry = dict(inputs={n: self.archive.store(x) for n, x in forms.items()}, outputs={})
            save(attempt, entry)
        selector = []
        if self.scene == "extension" and named:
            extension = scene_module().extension
            selector = ["--extension=" + extension.NAME]
            cf = cf.with_suffix(".cfe")
            base = directory / "base"
            extension.write_trees(self, src, base, named)
            if self.initialized and not named.keys() <= self.base_names:
                self.reset()
            if not self.initialized:
                # Publish the base before adopting its objects. Keep the
                # extension staged for both save and export.
                result = self.invoke(["create"], "--apply", "--force", "--import", base)
                if result.returncode:
                    raise NativeError("create", (result.stderr + "\n" + result.stdout).strip()
                                      or f"exit {result.returncode}")
                self.base_names = set(named)
                self.initialized = True
        else:
            self._write_config_tree(src, named)
        if self.initialized:
            result = self.invoke(["config", "import"], *selector, src)
        else:
            result = self.invoke(["create"], "--import", src)
        if result.returncode:
            text = result.stderr + "\n" + result.stdout
            message = "\n".join(error_entries(text))
            return {}, import_failure(result.returncode, message, full=text.strip() if selector else None)
        self.initialized = True
        export.mkdir()
        def perform(operation, path):
            result = self.invoke(["config", operation], *selector, path)
            if result.returncode:
                detail = "\n".join(error_entries(result.stderr + "\n" + result.stdout))
                raise NativeError(operation, detail or f"exit {result.returncode}")

        perform("save", cf)
        output = {}
        try:
            members = {k.lower(): v for k, v in fo.read_cf_members(cf).items()}
            for name, (uid, _) in named.items():
                body = fo.decode_cf_text_member(members[uid + ".0"])
                if not body.strip().startswith("{") or not body.strip().endswith("}") or "\ufffd" in body:
                    raise ValueError("invalid body")
                output[name] = dict(raw_body=body)
            perform("export", export)
            for name in named:
                xml = export / "CommonForms" / name / "Ext/Form.xml"
                exported = xml.read_text(encoding="utf-8-sig")
                ET.fromstring(exported)
                output[name]["exported_xml"] = exported
        except (ValueError, KeyError, IndexError, FileNotFoundError, ET.ParseError) as exc:
            raise NativeError("output", type(exc).__name__) from exc
        finally:
            if self.archive:
                for name in named:
                    xml = export / "CommonForms" / name / "Ext/Form.xml"
                    if "exported_xml" not in output.get(name, {}) and xml.is_file():
                        output.setdefault(name, {})["exported_xml"] = xml.read_text(
                            encoding="utf-8-sig", errors="replace")
                entry.update(outputs={n: self.archive.item(x) for n, x in output.items()},
                             lastCall=self.previous + self.calls)
                save(attempt, entry)
            if self.evidence:
                save(self.evidence / f"output-{self.calls:05}.json", output)
        return output, None

    def check_baseline(self):
        self.reset()
        try:
            _, error = self.run_attempt({})
            if error:
                raise NativeError("import", error)
        except (subprocess.TimeoutExpired, NativeError) as exc:
            raise RuntimeError("native environment failure: baseline " +
                               diagnostic(str(exc), self.root)) from exc
        finally:
            self.reset()
            self.crashes = 0

    def run_batch(self, forms):
        self.baseline_checked = False
        try:
            groups = {}
            for name, xml in forms.items():
                case = self.form_cases.get(name)
                key = case.key if case and case.key in self.export_failures else None
                groups.setdefault(key, {})[name] = xml
            accepted, failed = {}, {}
            for group in groups.values():
                ok, errors = self._batch(group)
                accepted.update(ok)
                failed.update(errors)
            if (not self.baseline_checked and failed and not accepted and
                    all(isinstance(e, NativeError) for e in failed.values())):
                self.check_baseline()
            return accepted, failed
        except CallLimit as exc:
            return {}, dict.fromkeys(forms, exc)

    def _batch(self, forms):
        pending, refused = forms.copy(), {}
        while pending:
            for name in list(pending):
                case = self.form_cases.get(name)
                if case and (guard := self.hangs.get(guard_key(case.key, case.host))):
                    refused[name] = HangGuard(guard["hostKind"], guard["hungSide"])
                    del pending[name]
            if not pending:
                break
            stage = side = None
            try:
                if self.counter is None:
                    self.check_budget()
                accepted, error = self.run_attempt(pending.copy())
                if error is None:
                    for name in accepted:
                        case = self.form_cases.get(name)
                        if case and pending[name] == case.variant and case.variant != case.control:
                            self.accepted_features.add(case.key)
                    return accepted, refused
            except CallLimit as exc:
                refused.update(dict.fromkeys(pending, exc))
                return {}, refused
            except subprocess.TimeoutExpired:
                stage, error = "timeout", f"exceeded {self.timeout}s"
                if len(pending) == 1 and (case := self.form_cases.get(next(iter(pending)))):
                    pair = guard_key(case.key, case.host)
                    side = "control" if pending[case.name] == case.control else "variant"
                    self.hangs[pair] = dict(feature=case.key, group=pair[1], hostKind=case.host,
                                            case=case.name, stage=stage, message=error, hungSide=side)
                    self.save_isolation()
            except NativeError as exc:
                stage, error = exc.stage, str(exc).removeprefix(exc.stage + ": ")
            # A single import can emit one form path, then unrelated context
            # on either stream. Isolate before attributing the entire message.
            extension_import = self.scene == "extension" and stage in (None, "import", "create")
            entries = error_entries(error) or ["empty diagnostic"]
            if re.search(r"access (?:is )?denied|permission denied|disk (?:is )?full|no space left|"
                         r"not enough space|licen[sc]e|отказано в доступе|недостаточно места|лицензи",
                         "\n".join(entries), re.I):
                raise RuntimeError("native environment failure: " + diagnostic("\n".join(entries), self.root))
            if extension_import:
                entries = [error]
            if stage == "timeout":
                self.reset_after_timeout()
            else:
                self.reset()
            if self.crashes >= 5:
                self.check_baseline()
                self.baseline_checked = True
            bad, group, hints = {}, None, set()
            for entry in entries:
                hits = set() if extension_import else suspects(entry, pending, self.form_types)
                if 1 < len(hits) < len(pending) and (not group or len(hits) < len(group)):
                    group = hits
                if len(pending) == 1:
                    hits = set(pending)
                if len(hits) == 1:
                    name, = hits
                    if len(pending) > 1 and not re.search(r"CommonForms[\\/]\w+[\\/]Ext[\\/]Form\.xml", entry, re.I):
                        hints.add(name)
                    else:
                        bad.setdefault(name, []).append(entry)
            if stage == "export" and not bad and not hints:
                suspects_by_word = export_suspects(error, pending, self.form_cases)
                if 0 < len(suspects_by_word) < len(pending):
                    hints = suspects_by_word
            if hints and not bad:
                accepted = {}
                for name in sorted(hints):
                    ok, failed = self._batch({name: pending.pop(name)})
                    accepted.update(ok)
                    refused.update(failed)
                ok, failed = self._batch(pending)
                return {**accepted, **ok}, {**refused, **failed}
            if not bad:
                # Multiple forms can contain the same literal. Test that subset
                # separately before assigning a refusal to any of its members.
                keys = list(pending)
                if stage == "timeout":
                    unseen = {n for n in keys if (case := self.form_cases.get(n))
                              and case.key not in self.accepted_features}
                    if 0 < len(unseen) < len(keys):
                        group = unseen
                if group:
                    keys.sort(key=lambda name: name not in group)
                mid = len(group) if group else len(keys) // 2
                accepted = {}
                for half in (keys[:mid], keys[mid:]):
                    ok, failed = self._batch({n: pending[n] for n in half})
                    accepted.update(ok)
                    refused.update(failed)
                return accepted, refused
            for name, messages in bad.items():
                message = diagnostic("\n".join(messages), self.root, multiline=extension_import)
                if stage == "export" and (case := self.form_cases.get(name)):
                    self.export_failures.add(case.key)
                    self.save_isolation()
                refused[name] = NativeError(stage, message, side) if stage else message
                del pending[name]
        return {}, refused


def calibrate(session, cases):
    # Include both the empty host and every context, including fallback shapes.
    hosts = sorted({c.host for c in cases})
    base = {h: (next(c.control for c in cases if c.host == h) if h in ADOPTED else
                render("", h, session.profile.xml_version, "Baseline", "", "")) for h in hosts}
    controls = {fo.sha256_text(xml): xml for xml in base.values()}
    contexts = {h: set() for h in hosts}
    for case in cases:
        for c in (case, *case.alternatives):
            digest = fo.sha256_text(c.control)
            controls[digest] = c.control
            contexts[c.host].add(digest)
    observations = {}
    for options in (False, True):
        group = {k: v for k, v in controls.items() if ("<FunctionalOptions" in v) == options}
        if group:
            observations.update(calibrate_controls(session, group))
    noise = {}
    for host, xml in base.items():
        digest = fo.sha256_text(xml)
        noise[host] = dict(observations[digest], controlSha256=digest,
                           byControl={k: observations[k] for k in sorted(contexts[host] - {digest})})
    session.noise = noise
    return noise


def calibration_for(noise, host, digest):
    if not isinstance(noise, dict) or not noise:
        return {}
    base = noise.get(host, {})
    if base and base.get("controlSha256", digest) == digest:
        return base
    return base.get("byControl", {}).get(digest, dict(status="control_refused",
                                                        message="missing calibration", paths=[]))


def calibrate_controls(session, controls):
    primary = {"Control" + k[:20]: xml for k, xml in controls.items()}
    aliases = {"Alias" + k[:20]: xml for k, xml in controls.items()}
    session.reset()
    first, failed = session.run_batch({**primary, **aliases})
    session.reset()
    second, rejected = session.run_batch(primary)
    noise = {}
    for host in controls:
        a, b = "Control" + host[:20], "Alias" + host[:20]
        error = failed.get(a) or failed.get(b) or rejected.get(a)
        if error:
            if isinstance(error, CallLimit):
                noise[host] = dict(status="not_probed", reason=str(error), paths=[])
                continue
            native = isinstance(error, NativeError)
            noise[host] = dict(status="native_error" if native else "control_refused",
                               message=str(error), reasonClass=error.stage if native else reason_class(error),
                               paths=[])
            continue
        raw = [item["raw_body"] for item in (first[a], first[b], second[a])]
        if archive := vars(session).get("archive"):
            for body in raw:
                archive.store(body)
        noise[host] = noise_observation(raw)
    return noise


def noise_observation(raw):
    base, alias, other = map(fo.parse_brace_ast, raw)
    names, databases = diff(base, alias), diff(base, other)
    edits = names + databases
    unstable = {d["path"] for d in edits if
                any(d[key].startswith("{") for key in ("control", "probe"))}
    paths = {d["path"] for d in edits if not any(d["path"].startswith(p) for p in unstable)}
    return dict(status="accepted", paths=sorted(paths), unstable=sorted(unstable),
                byName=names, byDatabase=databases, bodySha256=list(map(fo.sha256_text, raw)))


def encode(data):
    return (json.dumps(data, ensure_ascii=False, sort_keys=True, separators=(",", ":")) + "\n").encode()


def save(path, data):
    temp = path.with_suffix(".partial")
    temp.write_bytes(encode(data))
    temp.replace(path)


class Archive:
    """Private evidence. Indexes refer to the SHA-256 of uncompressed UTF-8."""

    def __init__(self, directory):
        self.directory = directory

    def index(self, kind, number, data):
        save(self.directory / f"{kind}-{number:08}.json", data)

    def blob(self, digest):
        if not re.fullmatch("[0-9a-f]{64}", digest):
            raise ValueError("invalid evidence digest")
        return self.directory / "objects" / digest[:2] / (digest + ".gz")

    def store(self, text):
        digest = fo.sha256_text(text)
        path = self.blob(digest)
        if not path.exists():
            path.parent.mkdir(parents=True, exist_ok=True)
            temp = path.with_suffix(".partial")
            temp.write_bytes(gzip.compress(text.encode(), mtime=0))
            temp.replace(path)
        return digest

    def text(self, digest):
        text = gzip.decompress(self.blob(digest).read_bytes()).decode()
        if fo.sha256_text(text) != digest:
            raise ValueError("evidence digest mismatch")
        return text

    def put(self, data):
        return self.store(encode(data).decode())

    def load(self, digest):
        return json.loads(self.text(digest))

    def item(self, data):
        return {k: self.store(v) for k, v in data.items()} if data else None

    def restore(self, item):
        return {k: self.text(v) for k, v in item.items()} if item else None

    def pair(self, case, control, variant, error):
        inputs = case_inputs(case)
        for key in ("control", "variant"):
            inputs[key] = self.store(inputs[key])
        entry = dict(case=inputs, control=self.item(control), variant=self.item(variant))
        if error:
            entry["error"] = dict(message=str(error), stage=getattr(error, "stage", None),
                                  skip=isinstance(error, CallLimit), host=getattr(error, "host", None),
                                  side=getattr(error, "side", None))
            if case.cells and isinstance(error, scene_module().cells.Refused):
                entry["error"]["exit"] = error.code
        return entry

    def unpack(self, entry):
        inputs = dict(entry["case"])
        for key in ("control", "variant"):
            inputs[key] = self.text(inputs[key])
        error = None
        if fault := entry.get("error"):
            error, stage = fault["message"], fault["stage"]
            if inputs.get("cells") and "exit" in fault:
                error = scene_module().cells.Refused(stage, error, fault["exit"])
            elif stage:
                detail = error.removeprefix(stage + ": ")
                if inputs.get("cells"):
                    # A cell diagnostic names the private database of the run.
                    detail = diagnostic(detail)
                error = NativeError(stage, detail, fault.get("side"))
            elif fault["skip"]:
                error = HangGuard(fault["host"], fault.get("side")) if fault["host"] else CallLimit(error)
        return Case(**inputs), self.restore(entry["control"]), self.restore(entry["variant"]), error


def evaluate(noise, case, control, variant, error):
    cal = calibration_for(noise, case.host, fo.sha256_text(case.control))
    row = measure(case, control, variant, error, cal)
    if not error and cal.get("status", "accepted") != "accepted":
        status = cal["status"] if cal["status"] != "control_refused" else "ambiguous"
        row.update(status=status, reason="control calibration failed: " + cal.get("reason", ""),
                   message=cal.get("message", ""), reasonClass=cal.get("reasonClass", "other"))
    return row


def shape_state(rows):
    kept = any(r.get("xmlValues") and r["xmlValues"] != r["control"]["xmlValues"] for r in rows)
    blocked = any(r["status"] in ("native_error", "not_probed", "ambiguous") for r in rows)
    return kept or blocked or any(r.get("exportOmitted") for r in rows)


def attempt_details(row):
    return {k: v for k, v in row.items() if k not in
            ("containers", "containerNoise", "control", "feature", "modelType", "hostKind", "evidence")}


def finish_shape(row, attempts, decided):
    if (not decided and "controlBodySha256" in row and not dropped_check_state(row) and
            not (row["status"] == "no_storage_change" and row.get("xmlExport") == "omitted"
                 and not any(v.get("xmlExport") == "present" for v in attempts))):
        row.update(status="not_probed", reason="no accepted XML shape")
    row["attempts"] = attempts


def representatives(cases, hints=()):
    """Screen the embedded controls, excluding scalar properties of their holders."""
    chosen = {}
    for case in cases:
        pair = guard_key(case.key, case.host)
        nested = case.kind in CHILD_KINDS or case.tag == "ChildItems"
        if nested or pair in hints:
            chosen.setdefault(pair, case)
    return sorted(chosen.items(), key=lambda item: item[0] not in hints)


def screen(session, cases, hints, progress=False):
    trials = representatives(cases, hints)
    for index, (pair, case) in enumerate(trials, 1):
        if pair in session.screened or pair in session.hangs:
            continue
        # Shape decisions belong to the complete domain in the ordinary batch.
        trial = replace(case, alternatives=())
        row = try_shapes(session, [trial])[case.name]
        if row.get("stage") == "timeout":
            # Keep the actual failure and its archived pair distinct from
            # subsequent exclusions, even across a restart.
            session.screen_timeouts[case.name] = row
        elif "evidence" in row and row["status"] != "native_error":
            session.trials[case.name] = dict(pair=pair, evidence=row["evidence"])
        session.screened.add(pair)
        session.save_isolation()
        if progress:
            print(f"{session.profile.version} screen {index}/{len(trials)} {case.key} {case.host}, "
                  f"{session.calls} calls, {session.timeouts} timeouts", flush=True)


def paired(session, cases):
    # Keep options metadata out of unrelated configurations.
    rows, groups = {}, {False: [], True: []}
    for c in cases:
        pair = guard_key(c.key, c.host)
        guard = vars(session).get("hangs", {}).get(pair)
        error = None
        if c.name in vars(session).get("screen_timeouts", {}):
            rows[c.name] = session.screen_timeouts[c.name]
        elif guard and guard["case"] == c.name:
            error = NativeError(guard["stage"], guard["message"], guard["hungSide"])
        elif (c.host == "InputField" and c.kind in ("Addition", "AutoCommandBar")
              and pair not in vars(session).get("screened", {}) and pair not in vars(session).get("hangs", {})
              and not c.selected):
            error = CallLimit("known native hang for nested input field")
        else:
            groups[c.kind == "FunctionalOption"].append(c)
        if error:
            rows[c.name] = measure(c, None, None, error)
            if archive := vars(session).get("archive"):
                rows[c.name]["evidence"] = archive.put([archive.pair(c, None, None, error)])
    for group in groups.values():
        if group:
            rows.update(try_shapes(session, group))
    for case in cases:
        yield rows[case.name]


def try_shapes(session, pending):
    controls, rows = {}, {}
    session.form_types = {c.name: c.kind for c in pending}
    attempts = {c.name: [] for c in pending}
    history = {c.name: [] for c in pending}
    archive = vars(session).get("archive")
    while pending:
        session.form_cases = {c.name: c for c in pending}
        # Reuse isolated first attempts while deciding fallback for the whole domain.
        cached = {}
        for c in pending:
            trial = vars(session).get("trials", {}).get(c.name)
            if archive and trial and not history[c.name]:
                entry, = archive.load(trial["evidence"])
                saved, control, variant, error = archive.unpack(entry)
                if saved.control != c.control or saved.variant != c.variant or saved.name != c.name:
                    raise ValueError("screened inputs changed")
                cached[c.name] = c, control, variant, error
        missing = {c.name: c.control for c in pending if c.name not in controls and c.name not in cached}
        accepted, failures = session.run_batch(missing) if missing else ({}, {})
        controls.update(accepted)
        inputs = {c.name: c.variant for c in pending if c.name in controls and c.name not in cached}
        variants, rejected = session.run_batch(inputs) if inputs else ({}, {})
        for c in pending:
            name = c.name
            pair = cached.get(name) or (c, controls.get(name), variants.get(name),
                                        failures.get(name) or rejected.get(name))
            if pair[1]:
                controls[name] = pair[1]
            rows[name] = evaluate(getattr(session, "noise", {}), *pair)
            if archive:
                history[name].append(archive.pair(*pair))
                rows[name]["evidence"] = archive.put(history[name])
        retry = []
        for group in families(pending):
            if group[0].evidence != "candidate" or group[0].selected:
                continue
            current = [rows[c.name] for c in group]
            decided = shape_state(current)
            fallback = not decided and all(
                c.alternatives and (c.name in controls or c.alternatives[0].control != c.control)
                for c in group)
            for c, row in zip(group, current, strict=True):
                attempts[c.name].append(attempt_details(row))
                if fallback:
                    alt = c.alternatives[0]
                    retry.append(alt)
                    if alt.control != c.control:
                        controls.pop(c.name, None)
                    continue
                finish_shape(row, attempts[c.name], decided)
        pending = retry
    return rows


def batches(cases, size, *, together=False):
    """Keep candidate decisions atomic even at a checkpoint boundary."""
    chunk = []
    for group in families(cases):
        if together or group[0].evidence == "candidate" and not group[0].selected:
            if chunk and len(chunk) + len(group) > size:
                yield chunk
                chunk = []
            chunk.extend(group)
        else:
            for case in group:
                if len(chunk) >= size:
                    yield chunk
                    chunk = []
                chunk.append(case)
    if chunk:
        yield chunk


RETRY_EVENT_STATUSES = ("native_error", "not_probed")


def collect(session, cases, path, size, progress=False, retry_errors=False, retry_events=False):
    """Checkpoint whole batches so interrupted pairs are never mixed."""
    path.mkdir(exist_ok=True)
    result = []
    completed = calls = skipped = 0
    chunks = list(batches(cases, size))
    for index, chunk in enumerate(chunks):
        checkpoint = path / f"{len(result)}.json"
        rows = read(checkpoint) if checkpoint.exists() else None
        if rows is not None:
            if len(rows) != len(chunk) or any(
                (r["feature"], r["hostKind"], r["label"]) != (c.key, c.host, c.label)
                or (r["controlSha256"], r["inputSha256"]) not in {
                    (fo.sha256_text(v.control), fo.sha256_text(v.variant)) for v in (c, *c.alternatives)}
                for r, c in zip(rows, chunk)
            ):
                raise ValueError("checkpoint inputs changed")
        retry = []
        if retry_events and rows:
            retry = [i for i, row in enumerate(rows) if row["status"] in RETRY_EVENT_STATUSES]
        if rows is None or retry or retry_errors and has_native_error(rows):
            if session is None:
                raise ValueError("incomplete run")
            initial = session.calls - session.timeouts if progress else 0
            if retry:
                # Event pairs are independent even within a partially failed checkpoint.
                for i, row in zip(retry, paired(session, [chunk[i] for i in retry]), strict=True):
                    rows[i] = row
            else:
                rows = list(paired(session, chunk))
            save(checkpoint, rows)
            if progress:
                completed += 1
                normal = session.calls - session.timeouts
                calls += normal - initial
                mean = (session.seconds - session.timeout_seconds) / max(1, normal)
                done = len(result) + len(chunk)
                remaining = len(chunks) - index - 1
                eta = mean * calls * remaining / completed
                skipped += sum(r["status"] == "not_probed" for r in rows)
                print(f"{session.profile.version} {done}/{len(cases)} probes, {skipped} skipped, "
                      f"{session.calls} calls, {session.timeouts} timeouts, "
                      f"{mean:.2f} s/call, ETA {eta:.0f}s", flush=True)
        elif progress:
            skipped += sum(r["status"] == "not_probed" for r in rows)
        if session is not None and "hangs" in vars(session):
            for case, row in zip(chunk, rows, strict=True):
                if "bodySha256" in row:
                    session.accepted_features.add(row["feature"])
                if row.get("stage") == "export":
                    session.export_failures.add(row["feature"])
                if row.get("stage") == "timeout":
                    host = row["hostKind"]
                    pair = guard_key(row["feature"], host)
                    session.hangs.setdefault(pair, dict(feature=case.key, group=pair[1], hostKind=host,
                                                        case=case.name, stage="timeout", hungSide=row["hungSide"],
                                                        message=row["message"].removeprefix("timeout: ")))
        result.extend(rows)
    return result


# These are XML inputs to try, never evidence of acceptance or wire values.
CANDIDATES = {
    "ButtonRepresentation": "Auto Text Picture PictureAndText TextAndPicture",
    "PictureBackgroundShowMode": "Auto DontShow Always Show Never OnHover",
    "PictureSize": "Stretch Proportionally RealSize AutoSize Tile",
    "OnMainServerUnavalableBehavior": "Auto MakeDisable DontChange Disable Hide Show Enable",
    "FillChecking": "DontCheck ShowError Auto",
    "FormElementCommandBarLocation": "Auto None Top Bottom Left Right",
    "FormElementTitleLocation": "Auto None Left Top Right Bottom LeftIfPossible",
    "DisplayImportance": "Auto VeryLow Low Usual High VeryHigh",
    "CommandActionPurpose": "Auto Client Server ClientAndServer",
    "CurrentRowUse": "Auto DontUse Use Required NotRequired",
    "SelectedRowsUse": "Auto DontUse Use Required NotRequired",
    "DefaultRepresentation": "Auto Text Picture PictureAndText",
    "InterfaceType": "Any Taxi Standard",
    "DataCompositionComplexSettingsViewMode": "Show Auto Normal Usual Extended Quick Simple",
    "DataCompositionSettingsViewMode": "All QuickAccess",
}


class Domains(dict):
    def __init__(self):
        super().__init__()
        self.sources = {}
        self.extra = {}

    def declare(self, name, labels, source):
        self[name] = labels
        self.sources[name] = source
        self.extra.pop(name, None)


def installed_domains(plugins):
    jars = list(plugins.glob("com._1c.g5.v8.dt.form.model_*.jar"))
    if len(jars) != 1:
        raise ValueError("expected one installed form model")
    # OSGi bundle versions can differ from the EDT product release.
    version = re.search(r"(?<!\d)(20\d\d\.\d+(?:\.\d+)?(?:\+\d+)?)",
                        plugins.parent.name) or re.search(r"_(20\d\d\.\d+(?:\.\d+)?(?:\+\d+)?)", jars[0].name)
    if not version or tuple(map(int, version[1].split("+")[0].split(".")[:2])) < (2025, 1):
        raise ValueError("unknown or unsupported EDT release")
    with zipfile.ZipFile(jars[0]) as archive:
        source = archive.read("model/Form.xcore").decode("utf-8-sig")
    # The phase 0 line reader silently drops inline literals and unrecognized
    # syntax. Refuse incomplete declarations instead of marking them complete.
    source = re.sub(r"/\*.*?\*/|//[^\n]*", "", source, flags=re.S)
    source = re.sub(r"@\w+(?:\.\w+)*(?:\([^)]*\))?", "", source)
    enums = {}
    for name, body in re.findall(r"\benum\s+\^?(\w+)\s*\{([^{}]*)\}", source):
        labels = []
        for line in re.split(r"[,\n]", body):
            if not line.strip():
                continue
            m = re.fullmatch(r'\^?(\w+)(?:\s+as\s+"([^"]+)")?(?:\s*=\s*-?\d+)?', line.strip())
            if not m:
                raise ValueError("unknown enum syntax in " + name)
            labels.append(m[2] or m[1])
        if not labels or len(set(labels)) != len(labels) or name in enums:
            raise ValueError("invalid enum " + name)
        enums[name] = labels
    if not enums or len(enums) != len(re.findall(r"\benum\s+\^?\w+\s*\{", source)):
        raise ValueError("incomplete Form.xcore declarations")
    return "Form.xcore " + version[1], enums


def domains(plugins=None):
    literals = Domains()
    for name, labels in CANDIDATES.items():
        literals.declare(name, labels.split(), "candidate")
    for features in read(MATRIX)["platforms"][0]["properties"].values():
        for rec in features.values():
            labels = [x[5:] for x in rec.get("probes", {}) if x.startswith("enum_")]
            if labels:
                source = "matrix, possibly cut at 12" if len(labels) == 12 else "matrix"
                literals.declare(rec["modelType"], labels, source)
    if plugins is not None:
        source, declared = installed_domains(plugins)
        for name, values in declared.items():
            literals.declare(name, values, source)
    mode = "DataCompositionComplexSettingsViewMode"
    if "Show" not in literals[mode]:
        literals[mode].append("Show")
        literals.extra[mode] = {"Show": "xml_2_21_writer"}
    return literals


def scalar(tag, kind, enums):
    if kind in enums:
        return [("enum_" + value, f"<{tag}>{value}</{tag}>") for value in enums[kind]]
    if kind in ("boolean", "Boolean"):
        return fo.synthesize_probe_xml_values(tag, "boolean", {})
    values = {
        "Date": ["2028-02-16T00:00:00", "2030-04-18T00:00:00"],
        "Shortcut": ["Ctrl+F6", "Shift+F7"],
        "int": ["7", "13", "0"],
        "double": ["7", "13"],
        "String": ["OracleProbeStr", "OtherProbeStr"],
    }
    if kind in values:
        return [(value, f"<{tag}>{value}</{tag}>") for value in values[kind]]
    alternatives = {
        "Color": ("#123456", "#654321"),
        "Font": ('height="12"', 'height="16"'),
        "Picture": ("StdPicture.Refresh", "StdPicture.Print"),
    }
    if kind == "Border":
        return [("border", f'<{tag} ref="style:ControlBorder"/>'), ("border2", f'<{tag} ref="0"/>')]
    if kind in alternatives:
        (label, xml), = fo.synthesize_probe_xml_values(tag, kind, {})
        return [(label, xml), (label + "2", xml.replace(*alternatives[kind]))]
    raise ValueError("unsupported scalar " + kind)


def attr(name, identifier, value_type):
    return (f'<Attribute name="{name}" id="{identifier}"><Type>'
            f'<v8:Type>{value_type}</v8:Type></Type></Attribute>')


def localized(text):
    return f"<v8:item><v8:lang>en</v8:lang><v8:content>{text}</v8:content></v8:item>"


# Keep previously tried names first so the original presence pairs are reusable.
EVENT_REGISTRY = ROOT / "crates/ibcmd-format-schema/src/form_events.rs"
EVENT_NAME = "EventHandler.event"
EVENT_HANDLER = "EventHandler.name"
EVENT_COLLECTION = "EventHandlerContainer.handlers"
HOST_EVENTS = {
    "Form": ("OnOpen", "OnClose", "OnCreateAtServer"),
    "InputField": ("OnChange", "StartChoice"),
    "LabelField": ("OnChange", "Click"),
    "PictureField": ("OnChange", "Click"),
    "CalendarField": ("OnChange", "Selection"),
    "ChartField": ("OnActivate", "Selection"),
    "GanttChartField": ("OnChange", "Selection"),
    "SpreadSheetDocumentField": ("OnChange", "Selection"),
    "HTMLDocumentField": ("OnChange", "DocumentComplete"),
    "GraphicalSchemaField": ("OnChange", "Selection"),
    "PlannerField": ("OnActivate", "Selection"),
    "Table": ("OnChange", "OnActivateRow"),
    "LabelDecoration": ("Click", "URLProcessing"),
    "PictureDecoration": ("Click", "Drag"),
    "Pages": ("OnCurrentPageChange",),
    "UsualGroup": ("Click",),
    # Both 2.20 and 2.21 control exports also retain these field events.
    "PeriodField": ("OnChange", "Selection"),
    "DendrogramField": ("OnChange", "Selection"),
    **dict.fromkeys(("CheckBoxField", "RadioButtonField", "TrackBarField", "FormattedDocumentField",
                     "TextDocumentField", "ProgressBarField", "GeographicalSchemaField",
                     "PDFDocumentField"), ("OnChange",)),
}


@cache
def registered_events():
    text = EVENT_REGISTRY.read_text(encoding="utf-8")
    registry = re.search(r"pub const FORM_EVENT_UUIDS:[^=]+=\s*&\[(.*?)\];", text, re.S)
    if not registry:
        raise ValueError("missing FORM_EVENT_UUIDS")
    table = registry[1].rstrip()
    entry = re.compile(r'\s*\(\s*"(\w+)",\s*"([^"]*)",\s*"([\w-]+)",\s*'
                       r'(?:"[0-9a-f-]+"|FIELD_ON_CHANGE_EVENT_UUID),?\s*\),')
    result = {}
    offset = 0
    while offset < len(table):
        match = entry.match(table, offset)
        if not match:
            raise ValueError("unrecognized FORM_EVENT_UUIDS entry")
        host, main_class, name = match.groups()
        result.setdefault(host, {}).setdefault(name, set()).add(main_class)
        offset = match.end()
    return result


def event_names(host):
    fallback = ("Click", "BeforeExecution", "AfterExecution") if host == "Button" else (
        "OnChange", "StartChoice", "Click", "Selection")
    names = list(HOST_EVENTS.get(host, fallback))
    if HOST_GROUP.get(host) == "Field":
        names.append("OnChange")
    names.extend(registered_events().get(host, ()))
    return tuple(dict.fromkeys(names))


def event_bindings(case):
    # Read the actual pair, including archives from earlier generators.
    return [[list(pair) for pair in bindings(target(ET.fromstring(xml), case.host))]
            for xml in (case.control, case.variant)]


def event_inputs(case, sides=None):
    return sorted({name for side in sides or event_bindings(case) for name, _ in side})


def event_xml(name, handler):
    return f'<Event name="{name}">{handler}</Event>'


def choice_item(value, title, picture=""):
    return ('<xr:Item><xr:Presentation/><xr:CheckState>0</xr:CheckState>'
            '<xr:Value xsi:type="FormChoiceListDesTimeValue">'
            f'<Presentation>{localized(title)}</Presentation>'
            f'<Value xsi:type="xs:string">{value}</Value>{picture}</xr:Value></xr:Item>')


def baseline(key, host):
    if key == "Decoration.formatted":
        return "<Title>" + localized("Caption") + "</Title>"
    if key.endswith(".functionalOptions"):
        return "<FunctionalOptions/>"
    if key.startswith("FormChoiceListDesTimeValue."):
        return "<ChoiceList>" + choice_item("Item", "Label") + "</ChoiceList>"
    if key == "FormChoiceParameterLink.datapath":
        return ("<ChoiceParameterLinks><xr:Link><xr:Name>Filter.Owner</xr:Name>"
                '<xr:DataPath xsi:type="xs:string">DataControl</xr:DataPath>'
                "<xr:ValueChange>Clear</xr:ValueChange></xr:Link></ChoiceParameterLinks>")
    if key == "FormTypeLink.datapath":
        return "<TypeLink><xr:DataPath>DataControl</xr:DataPath><xr:LinkItem>0</xr:LinkItem></TypeLink>"
    return ""

def link_prefix(key):
    return "SourceData" if key.startswith("FormChoiceParameterLink.") else "SourceValue"


def structured(key, host, tag, kind, enums):
    """Build XML subjects. All names refer to synthetic siblings or metadata."""
    def wrapped(values):
        return [(label, f"<{tag}>{content}</{tag}>") for label, content in values]

    if key == "Decoration.formatted":
        return [(v, f'<Title formatted="{v}">{localized("Caption")}</Title>') for v in ("true", "false")]
    if tag == "AssociatedTableElementId":
        return [(v, f'<{tag} xsi:type="xs:string">{v}</{tag}>') for v in ("7", "13", "0")]
    if tag == "@DisplayImportance":
        return [("enum_" + value, f'DisplayImportance="{value}"') for value in enums[kind]]
    if tag in ("UseAlways", "Save"):
        return wrapped((n, f"<Field>ProbeTarget.{n}</Field>") for n in ("FieldA", "FieldB"))
    if key in ("FormAttributeAdditionalColumns.tablePath", "FormAttribute.additionalColumns"):
        return wrapped((n, f'<AdditionalColumns table="ProbeTarget.{n}"/>') for n in ("FieldA", "FieldB"))
    if tag == "Action":
        return wrapped((n, n) for n in ("ActionA", "ActionB"))
    if tag == "@id":
        return [(n, f'id="{n}"') for n in ("91", "92")]
    if tag == "DataPath" or kind == "AbstractDataPath" and tag not in ("ChoiceParameterLinks", "TypeLink"):
        return wrapped((n, n) for n in ("DataA", "DataB"))
    if tag == "ChoiceList":
        entries = []
        for suffix in ("A", "B"):
            value = "Item" + suffix if key.endswith(".value") else "Item"
            if key.endswith(".choiceList"):
                value = "Entry" + suffix
            picture = ""
            title = "Label" + suffix if key.endswith(".presentation") else "Label"
            if key.endswith(".picture"):
                ref = "Refresh" if suffix == "A" else "Print"
                picture = f"<Picture><xr:Ref>StdPicture.{ref}</xr:Ref></Picture>"
            entries.append((suffix, choice_item(value, title, picture)))
        return wrapped(entries)
    if tag == "ChoiceParameterLinks":
        prefix = link_prefix(key)
        paths = (prefix + "A", prefix + "B", prefix + "Rows.Cell")
        return wrapped((n, f'<xr:Link><xr:Name>Filter.Owner</xr:Name><xr:DataPath xsi:type="xs:string">{n}'
                           "</xr:DataPath><xr:ValueChange>Clear</xr:ValueChange></xr:Link>") for n in paths)
    if tag == "TypeLink":
        return wrapped((n, f"<xr:DataPath>{n}</xr:DataPath><xr:LinkItem>0</xr:LinkItem>")
                       for n in ("DataA", "DataB"))
    if kind == "ChoiceParameter":
        return wrapped((n, '<app:item name="Filter.Owner"><app:value xsi:type="FormChoiceListDesTimeValue">'
                           f'<Presentation/><Value xsi:type="xs:string">{n}</Value></app:value></app:item>')
                       for n in ("Alpha", "Bravo"))
    if kind == "LocalStringMapEntry":
        texts = ("NFD=2", "NFD=4") if "Format" in tag else ("Alpha", "Bravo")
        return wrapped((text, localized(text)) for text in texts)
    if kind == "Command":
        return wrapped((n, n) for n in ("Form.Command.DoA", "Form.Command.DoB"))
    if kind == "TypeDescription":
        return wrapped((n, f"<v8:Type>{n}</v8:Type>") for n in ("xs:decimal", "xs:dateTime"))
    if key == "Button.parameter":
        return [(n, f'<{tag} xsi:type="xs:{typ}">{n}</{tag}>')
                for typ, n in (("decimal", "17"), ("string", "ButtonText"),
                               ("decimal", "29"), ("string", "OtherText"))]
    if kind == "Value":
        return [(n, f'<{tag} xsi:type="xs:decimal">{n}</{tag}>') for n in ("17", "29")]
    if kind == "AdjustableBoolean":
        return wrapped((n, f"<xr:Common>{n}</xr:Common>") for n in ("true", "false"))
    if kind == "FunctionalOption":
        return wrapped((n, f"<Item>FunctionalOption.{n}</Item>") for n in ("OptionA", "OptionB"))
    if kind == "FormAttribute":
        return wrapped((n, attr(n, 71, "xs:string")) for n in ("DataA", "DataB"))
    if kind in ("FormCommand", "FormParameter"):
        node = kind.removeprefix("Form")
        body = "<Type><v8:Type>xs:string</v8:Type></Type>" if node == "Parameter" else ""
        identity = "" if node == "Parameter" else ' id="71"'
        return wrapped((n, f'<{node} name="{n}"{identity}>{body}</{node}>') for n in ("NameA", "NameB"))
    if kind in ("FormAttributeColumn", "FormAttributeAdditionalColumns"):
        return wrapped((n, f'<Column name="{n}" id="81"><Type><v8:Type>xs:string</v8:Type>'
                           '</Type></Column>') for n in ("ColumnA", "ColumnB"))
    if kind == "FormItem":
        if tag == "ChildItems":
            return wrapped((n, f'<InputField name="{n}" id="81"/>') for n in ("ChildA", "ChildB"))
        return wrapped((n, n) for n in ("SourceA", "SourceB"))
    if host == "Table" and kind in ("Addition", "AutoCommandBar"):
        child = ET.fromstring(TEMPLATES[host]).find(tag)
        return [(n, ET.tostring(child, encoding="unicode").replace(child.get("name"), n, 1))
                for n in ("NestedA", "NestedB")]
    if kind in CHILD_KINDS:
        return [(n, f'<{tag} name="{n}" id="81"/>') for n in ("NestedA", "NestedB")]
    if kind == "String":
        suffix = fo.sha256_text(key + "/" + host)[:8]
        return wrapped((n + suffix, n + suffix) for n in ("OracleProbeStr", "OtherProbeStr"))
    return scalar(tag, kind, enums)


def context(key, host, tag, kind):
    attrs = commands = siblings = ""
    if tag == "ComplexSettingsViewMode":
        attrs = attr("Composer", 51, "dcsset:SettingsComposer")
    if tag == "CommandName":
        commands = "".join(f'<Command name="Do{x}" id="{i}"><Action>Handle{x}</Action></Command>'
                           for i, x in enumerate("AB", 51))
    if (kind == "AbstractDataPath" and tag not in ("UseAlways", "Save", "Columns") or
            tag in ("DataPath", "ChoiceParameterLinks", "TypeLink", "CollapsedRepresentationItem")):
        value_type = {
            "CalendarField": "xs:dateTime", "CheckBoxField": "xs:boolean",
            "ProgressBarField": "xs:decimal", "TrackBarField": "xs:decimal",
            "Table": "v8:ValueTable", "PictureField": "v8ui:Picture",
            "PeriodField": "v8:StandardPeriod", "ChartField": "chart:Chart",
            "SpreadSheetDocumentField": "mxl:SpreadsheetDocument",
        }.get(host, "xs:string")
        prefix = link_prefix(key) if tag == "ChoiceParameterLinks" else "Data"
        attrs = attr(prefix + "A", 51, value_type) + attr(prefix + "B", 52, value_type)
        if tag in ("ChoiceParameterLinks", "CollapsedRepresentationItem"):
            siblings = "".join(f'<InputField name="Source{x}" id="{i}"><DataPath>{prefix}{x}'
                               '</DataPath></InputField>' for i, x in enumerate("AB", 61))
    if key in ("FormChoiceParameterLink.datapath", "FormTypeLink.datapath"):
        attrs += attr("DataControl", 53, "xs:string")
        if tag == "ChoiceParameterLinks":
            siblings += '<InputField name="SourceControl" id="63"><DataPath>DataControl</DataPath></InputField>'
    if key == "AbstractDataPath.segments" or tag == "ChoiceParameterLinks":
        table = link_prefix(key) + "Rows" if tag == "ChoiceParameterLinks" else "DataRows"
        attrs += (f'<Attribute name="{table}" id="54"><Type><v8:Type>v8:ValueTable</v8:Type></Type>'
                  '<Columns><Column name="Cell" id="55"><Type><v8:Type>xs:string</v8:Type></Type>'
                  '</Column></Columns></Attribute>')
    return attrs, commands, siblings


def render(key, host, version, tag, kind, fragment):
    attrs, commands, siblings = context(key, host, tag, kind)
    parameters = ""
    template = TEMPLATES.get(host, "")
    if host == "ContextMenu":
        template = '<InputField name="Parent" id="40"><ContextMenu name="ProbeTarget" id="41"/></InputField>'
    elif host == "AutoCommandBar":
        template = TEMPLATES["Table"].replace('name="ProbeTarget"', 'name="Parent"').replace(
            'name="ProbeTargetCB"', 'name="ProbeTarget"')
    if host in ("Attribute", "Parameter", "Command"):
        default_type = ""
        if host != "Command" and (tag != "Type" or not fragment):
            base = "v8:ValueTable" if tag in ("Columns", "UseAlways", "Save") else "xs:string"
            default_type = f"<Type><v8:Type>{base}</v8:Type></Type>"
        identity = fragment if tag == "@id" and fragment else 'id="41"'
        if host == "Parameter":
            identity = ""
        body = "" if tag == "@id" else fragment
        if tag in ("Save", "UseAlways") or key.startswith("FormAttributeAdditionalColumns.") or key == "FormAttribute.additionalColumns":
            child_type = "xs:string" if tag != "Columns" else "v8:ValueTable"
            columns = "".join(f'<Column name="Field{x}" id="{i}"><Type><v8:Type>{child_type}</v8:Type>'
                              '</Type></Column>' for i, x in enumerate("AB", 71))
            if tag == "Columns":
                inner = fragment.removeprefix("<Columns>").removesuffix("</Columns>")
                if key == "FormAttributeAdditionalColumns.columns":
                    inner = f'<AdditionalColumns table="ProbeTarget.FieldA">{inner}</AdditionalColumns>'
                body = f"<Columns>{columns}{inner}</Columns>"
            else:
                body += f"<Columns>{columns}</Columns>"
        record = f'<{host} name="ProbeTarget" {identity}>{default_type}{body}</{host}>'
        if host == "Attribute":
            attrs += record
        elif host == "Command":
            commands += record
        else:
            parameters = f"<Parameters>{record}</Parameters>"
    props = ""
    if host == "Form":
        if tag.startswith("@"):
            xml = fo.wrap_form_xml(version)
            return xml.replace("<Form ", f"<Form {fragment} ", 1) if fragment else xml
        props = "INSERT_HERE"
    elif template:
        # Edit the unqualified template before wrapping it in Designer namespaces.
        item = ET.fromstring(template)
        node = target(item, host)
        node.set("id", "41")
        if tag == "ComplexSettingsViewMode":
            fragment = "<DataPath>Composer.UserSettings</DataPath>" + fragment
        if host == "PlannerField" and tag in ("MaxWidth", "MaxHeight"):
            fragment = f"<Auto{tag}>false</Auto{tag}>" + fragment
        if tag.startswith("@"):
            if fragment:
                node.set(tag[1:], fragment.split('"')[1])
        else:
            existing = node.find(tag)
            if existing is not None and fragment:
                if kind in ("Addition", "AutoCommandBar") and host == "Table":
                    node.insert(list(node).index(existing), ET.fromstring(fragment))
                    fragment = ""
                node.remove(existing)
            node.text = "INSERT_HERE"
        template = ET.tostring(item, encoding="unicode", short_empty_elements=False)
        template = template.replace("INSERT_HERE", fragment)
    if host == "Form" and tag in ("Parameters", "Commands"):
        return fo.wrap_form_xml(version, extra_tail=fragment)
    if host == "Form" and tag in ("Attributes", "ChildItems", "AutoCommandBar"):
        xml = fo.wrap_form_xml(version, child_items=siblings, attributes=attrs, commands=commands)
        return re.sub(f"<{tag}[^>]*/>", fragment, xml, count=1) if fragment else xml
    xml = fo.wrap_form_xml(version, props, template + siblings, attrs, commands, parameters).replace(
        "INSERT_HERE", fragment)
    for prefix, ns in (("chart", "chart"), ("mxl", "spreadsheet")):
        if f">{prefix}:" in xml:
            xml = xml.replace("<Form ", f'<Form xmlns:{prefix}="http://v8.1c.ru/8.2/data/{ns}" ', 1)
    return xml


def collection_samples(key, host, tag, kind, samples):
    # Two singleton alternatives keep value and cardinality independent.
    (_, first), (_, second) = samples[:2]
    opening, closing = f"<{tag}>", f"</{tag}>"
    if key == "AbstractDataPath.segments":
        return samples + [("nested", "<DataPath>DataRows.Cell</DataPath>")]
    if key == "FormChoiceListDesTimeValue.presentation":
        extra = localized("Bravo").replace(">en<", ">de<")
        empty = first.replace(localized("LabelA"), "")
        return samples + [("empty", empty), ("pair", first.replace("</Presentation>", extra + "</Presentation>"))]
    a = first.removeprefix(opening).removesuffix(closing)
    b = second.removeprefix(opening).removesuffix(closing)
    if kind == "LocalStringMapEntry":
        b = b.replace(">en<", ">de<")
    b = b.replace('id="71"', 'id="72"').replace('id="81"', 'id="82"')
    b = b.replace("Filter.Owner", "Filter.Other")
    label = "Source" if tag == "ChoiceParameterLinks" else "pair"
    return samples + [(label, opening + a + b + closing)]


def candidate_shapes(case):
    """Try the catalogue element, then an alternative on the same control."""
    tag, xml = case.tag, case.fragment
    simple = re.fullmatch(r"<\w+>([^<]+)</\w+>", xml)
    if case.kind == "OnMainServerUnavalableBehavior":
        other = xml.replace(tag, "OnMainServerUnavailableBehavior")
        alt = replace(case, tag="OnMainServerUnavailableBehavior", fragment=other,
                      variant=case.variant.replace(xml, other, 1))
    elif simple:
        attr_xml = f'{tag}="{simple[1]}"'
        pattern = r"<Form " if case.host == "Form" else rf'<{case.host} name="ProbeTarget"'
        variant, count = re.subn(pattern, lambda m: m[0] + " " + attr_xml + " ",
                                 case.control, count=1)
        if count != 1:
            raise ValueError("missing candidate host")
        alt = replace(case, tag="@" + tag, fragment=attr_xml, variant=variant)
    else:
        if tag == "TypeLink":
            other = xml.replace("TypeLink>", "LinkByType>")
            tag = "LinkByType"
        elif case.kind == "Value":
            other = f"<{tag}>{case.label}</{tag}>"
        elif case.kind == "AdjustableBoolean":
            other = xml.replace("<xr:Common>", '<xr:Common xsi:type="xs:boolean">')
        elif case.kind == "LocalStringMapEntry":
            other = f"<{tag}>" + " ".join(re.findall(r"<v8:content>(.*?)</v8:content>", xml)) + f"</{tag}>"
        elif case.kind == "Color":
            other = xml.replace(' xsi:type="v8ui:Color"', "")
        elif case.kind == "Font":
            other = xml.replace(' ref="sys:DefaultGUIFont"', "")
        elif case.kind == "Picture":
            other = xml.replace("<xr:LoadTransparent>true</xr:LoadTransparent>", "")
        else:
            raise ValueError("missing XML alternative for " + case.key)
        alt = replace(case, tag=tag, fragment=other, variant=case.variant.replace(xml, other, 1))
    if case.key == "FormTypeLink.datapath":
        alt = replace(alt, control=case.control.replace("TypeLink>", "LinkByType>"))
    if alt.variant == case.variant:
        raise ValueError(f"duplicate shape for {case.key}")
    return replace(case, alternatives=(alt,))


# These experiments change different members under a shared XML wrapper.
FACETS = {
    "EventHandler.event": "/Event/@name", "EventHandler.name": "/Event",
    "FormAttribute.additionalColumns": "/AdditionalColumns",
    "FormAttributeAdditionalColumns.tablePath": "/AdditionalColumns",
    "FormAttributeAdditionalColumns.columns": "/AdditionalColumns/Column",
    "FormChoiceListDesTimeValue.picture": "/Item/Value/Picture",
    "FormChoiceListDesTimeValue.presentation": "/Item/Value/Presentation",
    "FormChoiceListDesTimeValue.value": "/Item/Value/Value",
    "FormChoiceParameterLink.datapath": "/Link/DataPath",
    "FormTypeLink.datapath": "/DataPath", "Decoration.formatted": "/@formatted",
}
OWNER_GROUPS = {"FormField": {"Field"}, "FormGroup": {"Group"}, "Decoration": {"Decoration"},
                "Addition": {"Addition"}, "Group": {"Group"}, "DataItem": {"Field", "Table"}}


def ownership(key, host):
    cls = key.split(".")[0]
    if cls in OWNER_GROUPS:
        return 1 if HOST_GROUP.get(host) in OWNER_GROUPS[cls] else 3
    if cls in SHARED or (cls not in SPECIAL and cls not in fo.XCORE_CLASS_TO_HOST):
        return 2
    return 0 if HOST_TAG.get(host, host) in (SPECIAL.get(cls), fo.XCORE_CLASS_TO_HOST.get(cls)) else 3


def measurements(plan):
    groups = {}
    for key, row in plan.items():
        if key not in ELEMENT_TYPES:
            for host in row["hosts"]:
                groups.setdefault((host, row["xmlTag"] + FACETS.get(key, "")), []).append(key)
    for (host, _), keys in groups.items():
        # Prefer a concrete host declaration and a complete collection domain.
        keys.sort(key=lambda k: (ownership(k, host), not plan[k].get("collection"),
                                 k.endswith("8315"), k != "FormCommand.action", k))
        yield host, keys[0], keys


def generate(plan, version, enums):
    cases = []
    for host, key, _ in sorted(measurements(plan), key=lambda item: item[1]):
        row = plan[key]
        tag, kind = row["xmlTag"], row["modelType"]
        args = key, host, version, tag, kind
        if tag == "Events":
            # Inserting a single binding measures both membership and the collection.
            if key == EVENT_COLLECTION and host in plan.get(EVENT_NAME, {}).get("hosts", ()):
                continue
            for name in event_names(host):
                control = ""
                handler = "EntryA"
                if key == EVENT_HANDLER:
                    control = "<Events>" + event_xml(name, "HandleA") + "</Events>"
                    handler = "HandleB"
                xml = "<Events>" + event_xml(name, handler) + "</Events>"
                cases.append(Case(key, host, kind, tag, name, xml,
                                  render(*args, control), render(*args, xml)))
            continue
        control = render(*args, baseline(key, host))
        samples = structured(key, host, tag, kind, enums)
        if row.get("collection"):
            samples = collection_samples(key, host, tag, kind, samples)
        for label, xml in samples:
            variant = render(*args, xml)
            case = Case(key, host, kind, tag, label, xml, control, variant,
                        row.get("shapeEvidence", "candidate"))
            cases.append(candidate_shapes(case) if case.evidence == "candidate" else case)
    if len({c.name for c in cases}) != len(cases):
        raise ValueError("duplicate case")
    return cases


def profile(spec, root):
    if not re.fullmatch(r"\d+\.\d+\.\d+\.\d+:2\.\d+", spec):
        raise ValueError("expected BUILD:XML")
    build, xml = spec.split(":")
    major, minor, patch, _ = map(int, build.split("."))
    if (major, minor, patch) < (8, 3, 27) or int(xml.split(".")[-1]) < 20:
        raise ValueError("unsupported platform or XML")
    exe = root.resolve() / build / "bin/ibcmd.exe"
    return fo.PlatformProfile(build, str(exe), xml, f"Version{major}_{minor}_{patch}",
                              (major, minor) >= (8, 5))

def sources(scene=None):
    paths = [SEMANTICS, MATRIX, EVENT_REGISTRY, Path(fo.__file__), Path(__file__)]
    if scene:
        # The later scenes build on the dynamic list module.
        paths += [Path(scene_module().__file__), Path(scene_module().lists.__file__)]
        if scene == "extension":
            paths.append(Path(scene_module().extension.__file__))
        if scene in ("settings", "all"):
            settings = scene_module().settings
            paths.append(Path(settings.__file__))
            # The accepted fragments define the probes as much as the module.
            paths.extend(sorted(Path(settings.SHAPES).glob("*.xml")))
        if scene in ("cells", "all"):
            paths.append(Path(scene_module().cells.__file__))
    return {p.name: fo.sha256_file(p) for p in paths}


def manifest(args):
    profiles = [profile(item, args.ibcmd_root) for item in args.platforms]
    if len({p.version for p in profiles}) != len(profiles):
        raise ValueError("duplicate build")
    enums = domains(args.edt_plugins_dir)
    scene = getattr(args, "scene", None)
    if scene:
        enums = scene_module().declare_domains(enums, scene)
    info = dict(batchSize=args.batch_size, enums=enums, enumSources=enums.sources,
                literalSources=enums.extra,
                platforms=[dict(platform=p.version, xmlVersion=p.xml_version,
                                compatibilityMode=p.compat_mode, ibcmdSha256=fo.sha256_file(p.ibcmd_path))
                           for p in profiles],
                sources=sources(scene))
    if scene:
        # A stage 1 manifest has no scene key, so a resumed stage 1 collection
        # keeps comparing equal.
        info["scene"] = scene
        for module in (scene_module(), scene_module().lists):
            path = Path(module.__file__)
            info["sources"][path.name] = fo.sha256_file(path)
        if scene in ("settings", "all"):
            settings = scene_module().settings
            for path in [Path(settings.__file__), *sorted(Path(settings.SHAPES).glob("*.xml"))]:
                info["sources"][path.name] = fo.sha256_file(path)
        if scene in ("cells", "all"):
            path = Path(scene_module().cells.__file__)
            info["sources"][path.name] = fo.sha256_file(path)
    return info


def open_session(args, info):
    p = profile(info["platform"] + ":" + info["xmlVersion"], args.ibcmd_root)
    if fo.sha256_file(p.ibcmd_path) != info["ibcmdSha256"]:
        raise ValueError("native executable changed")
    session = Native(p, args.work, args.min_free_gb, args.timeout)
    session.cleanup_limit = getattr(args, "cleanup_limit", 60)
    session.scene = getattr(args, "scene", None)
    return session


def load_calibration(session, cases, directory, retry):
    path = directory / "noise.json"
    cached = read(path) if path.exists() else None
    if cached and not (retry and has_native_error(cached)):
        session.noise = cached
    else:
        save(path, calibrate(session, cases))


def has_native_error(value):
    if isinstance(value, dict):
        return (value.get("status") == "native_error" or value.get("reason") == "hang guard"
                or any(map(has_native_error, value.values())))
    if isinstance(value, list):
        return any(map(has_native_error, value))
    return False


def isolation_hints(source, plan):
    if source.is_dir():
        direct = source / "isolation.json"
        files = [direct] if direct.is_file() else sorted(source.glob("*/isolation.json"))
    else:
        files = [source]
    if not files:
        raise ValueError("no isolation log in source directory")
    pairs, hashes = set(), []
    for path in files:
        data = path.read_bytes()
        state = json.loads(data)
        if not isinstance(state, dict) or not isinstance(state.get("timeouts"), list):
            raise ValueError("invalid isolation log")
        hashes.append(fo.sha256_text(data.decode("utf-8")))
        for entry in state["timeouts"]:
            if not isinstance(entry, list) or len(entry) != 3 or not all(isinstance(x, str) for x in entry):
                raise ValueError("invalid isolation entry")
            key, group, host = entry
            if guard_key(key, host) != (key, group):
                raise ValueError("inconsistent isolation group")
            if key in plan and host in plan[key]["hosts"]:
                pairs.add((key, group))
    return dict(sha256=sorted(hashes), pairs=[list(pair) for pair in sorted(pairs)])


def host_missing(host, item):
    root = ET.fromstring(item["exported_xml"])
    if any(x.get("name") == "ProbeTarget" for x in root.iter()):
        return False
    try:
        record(fo.parse_brace_ast(item["raw_body"]), host, "41")
    except Uncertain as exc:
        return str(exc) == "record not found"
    return False


def check_hosts(session, cases, directory, retry=False):
    hosts = sorted(CHECK_HOSTS.intersection(c.host for c in cases))
    if not hosts:
        return {}, cases
    cache = directory / "hosts.json"
    checks = read(cache) if cache.exists() else {}
    pending = [h for h in hosts if h not in checks or (retry and "stage" in checks[h])]
    if pending:
        forms = {h: render("", h, session.profile.xml_version, "Baseline", "", "") for h in pending}
        results, errors = session.run_batch(forms)
        for host in pending:
            if host in errors:
                error = errors[host]
                item = dict(message=str(error))
                if isinstance(error, NativeError):
                    item["stage"] = error.stage
            else:
                item = results[host]
            checks[host] = session.archive.item(item)
        save(cache, checks)
    if sorted(checks) != hosts:
        raise ValueError("incomplete host checks")
    dropped = unusable_hosts(checks, session.archive)
    return checks, [c for c in cases if c.host not in dropped]


SEPARATE_SCENES = "run each scene separately: cells requires its own collector"


def unusable_hosts(checks, archive):
    """Hosts whose control was refused or whose target record the writer dropped."""
    return {h for h, item in checks.items()
            if "message" in item or host_missing(h, archive.restore(item))}


def scheduled_cases(cases, checks, directory):
    """Group cases by the directory that holds their calibration and checkpoints."""
    schedules = {}
    for case in cases:
        path = directory / case.host if case.host in checks else directory
        schedules.setdefault(path, []).append(case)
    return schedules


def index_would_change(info, plan, meta, directory, retry):
    """Report whether this run would write a base index other than the recorded one.

    A supplementary event collection records the SHA-256 of the base index bytes,
    so a replacement invalidates it. Rebuild the index from the state the run
    would reuse, with the same retry rules as check_hosts, load_calibration and
    collect: without --retry-errors a recorded host check, calibration or
    checkpoint is reused as it is, failed or not; with it, a native error is
    repeated. A missing calibration or checkpoint always produces new evidence,
    and a checkpoint of another length belongs to other inputs.
    """
    cases = generate(plan, info["xmlVersion"], meta["enums"])
    index = directory / "index.json"
    if not index.exists():
        return True
    hosts = sorted(CHECK_HOSTS.intersection(c.host for c in cases))
    cache = directory / "hosts.json"
    # check_hosts ignores the cache when the inventory asks for no host check.
    checks = read(cache) if cache.exists() and hosts else {}
    if sorted(checks) != hosts or any(h not in checks or (retry and "stage" in checks[h])
                                      for h in hosts):
        return True
    archive = Archive(directory)
    cases = [c for c in cases if c.host not in unusable_hosts(checks, archive)]
    noise, pairs = {}, {}
    for path, group in scheduled_cases(cases, checks, directory).items():
        calibration = path / "noise.json"
        cached = read(calibration) if calibration.exists() else None
        if not cached or (retry and has_native_error(cached)):
            return True
        noise.update(cached)
        offset = 0
        for chunk in batches(group, meta["batchSize"]):
            checkpoint = path / f"{offset}.json"
            offset += len(chunk)
            if not checkpoint.exists():
                return True
            rows = read(checkpoint)
            if len(rows) != len(chunk):
                # collect refuses it too, but only after the manifest and names are written.
                raise ValueError("checkpoint inputs changed")
            if retry and has_native_error(rows):
                return True
            for case, row in zip(chunk, rows, strict=True):
                if "evidence" not in row:
                    return True
                pairs[case.name] = row["evidence"]
    candidate = dict(noise=fo.sha256_text(encode(noise).decode()), hostChecks=checks, pairs=pairs)
    return index.read_bytes() != encode(candidate)


def run(args, meta, plan):
    if meta.get("scene") == "all":
        raise ValueError(SEPARATE_SCENES)
    meta = dict(meta, inventory=plan, evidenceVersion=1)
    file = args.work / "manifest.json"
    previous = read(file) if file.exists() else None
    if previous is not None:
        # Freeze the original schedule even if the source collection is still running.
        if "isolationHints" in previous:
            meta["isolationHints"] = previous["isolationHints"]
        if previous != meta:
            raise ValueError("different inputs, use a new work directory")
    # The guard below needs only the inventory, the platform profiles and the
    # batch size; isolation hints from --isolation-from shape screening alone.
    replaced = [info["platform"] for info in meta["platforms"]
                # An interrupted first collection has a schedule but no index yet.
                if any((args.work / info["platform"] / "events" / name).exists()
                       for name in ("index.json", "schedule.json"))
                and index_would_change(info, plan, meta, args.work / info["platform"],
                                       args.retry_errors)]
    if replaced:
        raise ValueError("; ".join(
            f"{platform}: this run would replace the base index that the supplementary event "
            f"collection refers to; move {args.work / platform / 'events'} away, run again, "
            f"then collect the events again" for platform in replaced))
    if previous is None:
        if args.isolation_from:
            meta["isolationHints"] = isolation_hints(args.isolation_from, plan)
        save(file, meta)
    hints = {tuple(pair) for pair in meta.get("isolationHints", {}).get("pairs", [])}
    for info in meta["platforms"]:
        session = open_session(args, info)
        try:
            cases = (scene_module().cases(plan, info["xmlVersion"], meta["enums"], meta["scene"])
                     if meta.get("scene") else generate(plan, info["xmlVersion"], meta["enums"]))
            directory = args.work / info["platform"]
            directory.mkdir(exist_ok=True)
            session.meter(directory / "calls.json")
            if args.retry_errors:
                session.retry_timeouts()
            session.archive = Archive(directory)
            if meta.get("scene") == "cells":
                # The scene writes into a stored body, so it collects itself.
                scene_module().run_cells(session, directory, plan, info, args)
                continue
            checks, cases = check_hosts(session, cases, directory, args.retry_errors)
            # A host admitted on retry must not change completed batch boundaries.
            schedules = scheduled_cases(cases, checks, directory)
            save(directory / "names.json", {c.name: [c.key, c.host, c.label] for c in cases})
            noise = {}
            for path, group in schedules.items():
                path.mkdir(exist_ok=True)
                load_calibration(session, group, path, args.retry_errors)
                noise.update(session.noise)
            session.noise = noise
            screen(session, cases, hints, progress=True)
            pairs = {}
            for path, group in schedules.items():
                rows = collect(session, group, path, meta["batchSize"], progress=True,
                               retry_errors=args.retry_errors)
                pairs.update((c.name, r["evidence"]) for c, r in zip(group, rows, strict=True))
            save(directory / "index.json", dict(noise=session.archive.put(noise), hostChecks=checks,
                                                pairs=pairs))
        finally:
            session.close()
            args.cleanup_limit = session.cleanup_limit
            print(info["platform"], session.calls, "native calls this invocation")


def event_checkpoint_dir(root, generation):
    return root / f"retry-{generation}" if generation else root


def collection_index(directory, *, resuming=False):
    index = read(directory / "index.json")
    names = read(directory / "names.json")
    if (not names and not index.get("hostChecks")) or names.keys() != index["pairs"].keys():
        raise ValueError("incomplete evidence index")
    extra = directory / "events" / "index.json"
    extension = read(extra) if extra.exists() else None
    generation = extension.get("generation", 0) + 1 if extension is not None else 0
    if not resuming and (event_checkpoint_dir(extra.parent, generation) / "schedule.json").exists():
        raise ValueError("incomplete event collection")
    if extension is not None:
        if extension["base"] != fo.sha256_file(directory / "index.json"):
            raise ValueError("event collection base changed")
        for name, (key, _, _) in list(names.items()):
            if key in (EVENT_NAME, EVENT_HANDLER, EVENT_COLLECTION):
                del names[name], index["pairs"][name]
        if (not extension["pairs"] or extension["names"].keys() != extension["pairs"].keys()
                or not set(extension["inputs"]) <= extension["pairs"].keys()
                or names.keys() & extension["pairs"].keys()
                or any(k not in (EVENT_NAME, EVENT_HANDLER, EVENT_COLLECTION)
                       for k, _, _ in extension["names"].values())):
            raise ValueError("invalid event index")
        names.update(extension["names"])
        index["pairs"].update(extension["pairs"])
        index["noise"] = extension["noise"]
    return index, names


def event_calibration(session, pending, path, noise, retry):
    cached = path / "noise.json"
    if cached.exists():
        noise = read(cached)
    controls = {}
    for case in pending:
        digest = fo.sha256_text(case.control)
        base = noise[case.host]
        cal = calibration_for(noise, case.host, digest)
        if ((digest != base["controlSha256"] and digest not in base["byControl"])
                or retry and cal["status"] in RETRY_EVENT_STATUSES):
            controls[digest] = case.control
    if controls:
        additions = calibrate_controls(session, controls)
        for case in pending:
            digest = fo.sha256_text(case.control)
            if digest in additions:
                base = noise[case.host]
                if digest == base["controlSha256"]:
                    noise[case.host] = dict(additions[digest], controlSha256=digest, byControl=base["byControl"])
                else:
                    base["byControl"][digest] = additions[digest]
    save(cached, noise)
    return noise


def event_status(entry, noise):
    if fault := entry.get("error"):
        if fault["skip"]:
            return "not_probed"
        return "native_error" if fault["stage"] else "refused"
    case = entry["case"]
    return calibration_for(noise, case["host"], case["control"])["status"]


def event_totals(platform, counts):
    print(f"{platform} event pairs remaining: {counts['native_error']} native errors, "
          f"{counts['not_probed']} skipped, {counts['refused'] + counts['control_refused']} refused", flush=True)


def extend_events(args, meta):
    """Checkpoint a replacement event schedule beside an immutable base index."""
    if meta.get("evidenceVersion") != 1:
        raise ValueError("collection lacks portable evidence")
    plan = {k: v for k, v in meta["inventory"].items() if v["xmlTag"] == "Events"}
    for info in meta["platforms"]:
        directory = args.work / info["platform"]
        archive = Archive(directory)
        index, names = collection_index(directory, resuming=True)
        noise = archive.load(index["noise"])
        saved = {}
        hosts = set()
        for name, (key, host, label) in names.items():
            if key not in plan:
                continue
            hosts.add(host)
            for entry in archive.load(index["pairs"][name]):
                case = entry["case"]
                if [case["key"], case["host"], case["label"]] != [key, host, label]:
                    raise ValueError("mismatched event evidence")
                pair = host, case["control"], case["variant"]
                if pair not in saved or "error" in saved[pair]:
                    saved[pair] = entry
        cases = [c for c in generate(plan, info["xmlVersion"], {}) if c.host in hosts]
        reuse, pending = {}, []
        for case in cases:
            pair = case.host, fo.sha256_text(case.control), fo.sha256_text(case.variant)
            entry = saved.get(pair)
            if entry is None or (args.retry_errors and event_status(entry, noise) in RETRY_EVENT_STATUSES):
                pending.append(case)
            else:
                reuse[case.name] = entry
        root = directory / "events"
        current = root / "index.json"
        # A completed schedule's offsets refer to the old set of missing pairs.
        # Commit the new index only once every replacement has a checkpoint.
        generation = read(current).get("generation", 0) + 1 if current.exists() else 0
        path = event_checkpoint_dir(root, generation)
        if root.is_symlink() or path.is_symlink():
            raise ValueError("event directory must be local")
        schedule = dict(base=fo.sha256_file(directory / "index.json"), sources=sources(),
                        inputs=[c.name for c in pending])
        if generation:
            schedule.update(generation=generation, previous=fo.sha256_file(current))
        schedule_file = path / "schedule.json"
        if schedule_file.exists() and read(schedule_file) != schedule:
            raise ValueError("event schedule changed")
        completed = offset = 0
        for group in batches(pending, meta["batchSize"]):
            checkpoint = path / f"{offset}.json"
            if not checkpoint.exists():
                break
            offset += len(group)
            completed += len(group)
            if args.retry_errors:
                completed -= sum(row["status"] in RETRY_EVENT_STATUSES for row in read(checkpoint))
        print(info["platform"], len(pending) - completed, "new event probes,",
              len(reuse) + completed, "reused", flush=True)
        counts = Counter(event_status(entry, noise) for entry in reuse.values())
        if not pending:
            event_totals(info["platform"], counts)
            continue
        if args.plan_only:
            continue
        session = open_session(args, info)
        try:
            path.mkdir(exist_ok=True)
            save(schedule_file, schedule)
            session.archive = archive
            session.meter(directory / "calls.json")
            if args.retry_errors:
                session.retry_timeouts({guard_key(c.key, c.host) for c in pending})
            session.noise = event_calibration(session, pending, path, noise, args.retry_errors)
            rows = collect(session, pending, path, meta["batchSize"], progress=True,
                           retry_events=args.retry_errors)
            pairs = {c.name: row["evidence"] for c, row in zip(pending, rows, strict=True)}
            for case in cases:
                if case.name in reuse:
                    # Preserve the archived observations under the new trial key.
                    _, control, variant, error = archive.unpack(reuse[case.name])
                    pairs[case.name] = archive.put([archive.pair(case, control, variant, error)])
            save(current, dict(schedule, pairs=pairs, noise=archive.put(session.noise),
                               names={c.name: [c.key, c.host, c.label] for c in cases}))
            counts.update(r["status"] for r in rows)
            event_totals(info["platform"], counts)
        finally:
            session.close()


def insertion_points(records):
    points = {}
    nested = {}
    for rec in records:
        host = points.setdefault(rec["hostKind"], [])
        lists = nested.setdefault(rec["hostKind"], set())
        for row in rec.get("probes", {}).values():
            for d in row.get("diffs", []):
                if d.get("kind") != "region" or row["status"] != "region":
                    continue
                if d["path"]:
                    lists.add((d["path"], rec["feature"]))
                    continue
                point = {k: d[k] for k in ("start", "controlLength", "probeLength")}
                point["scope"] = "root level only"
                point["feature"] = rec["feature"]
                before, after = (fo.parse_brace_ast(d[k]) for k in ("control", "probe"))
                if len(set(d["slide"])) > 1:
                    point["slide"] = d["slide"]
                elif (before and after and all(isinstance(x, str) and x.isdecimal()
                                               for x in (before[0], after[0]))):
                    # Both intervals must fit a count followed by fixed-width entries.
                    count = max(int(before[0]), int(after[0]))
                    width = (max(len(before), len(after)) - 1) // max(1, count)
                    if width and all(len(v) == 1 + width * int(v[0]) for v in (before, after)):
                        point["countMember"] = d["start"]
                if point not in host:
                    host.append(point)
    for host in points.values():
        host.sort(key=lambda p: (p["start"], p["feature"], p["controlLength"], p["probeLength"]))
    for rec in records:
        paths = set(rec.get("controlWireByPath", {}))
        if "containerSlot" in rec:
            paths.add(rec["containerSlot"])
        for event in rec.get("events", {}).values():
            paths.update(event[key] for key in ("listPath", "handlerSlot") if event.get(key))
        for row in rec.get("probes", {}).values():
            for edit in row.get("diffs", []):
                paths.add(edit["path"] or f"[{edit['start']}]")
        if any(path.startswith(parent + "[") for parent, feature in nested[rec["hostKind"]]
               if feature != rec.get("feature") for path in paths):
            rec["nestedShift"] = True
        if any(int(path[1:path.index("]")]) >= p["start"] + p["controlLength"]
               for p in points[rec["hostKind"]] if p["feature"] != rec.get("feature") for path in paths):
            rec["afterInsertion"] = True
    return points


def event_evidence(rows):
    """Join presence and handler trials only within the same host and build."""
    events = {name: dict(status="unproven") for row in rows for name in row["eventNames"]}
    usable = [r for r in rows if r["status"] in SUCCESSFUL and r.get("containers")]
    # Prefer direct presence trials. Older archives also compare one singleton
    # to another or remove the last binding, so check both sides against the
    # empty record observed for this host.
    presence = [r for r in usable if r["feature"] != EVENT_HANDLER]
    empty = {body for row in presence for side, body in zip(
        row["eventBindings"], (row["containers"][0], row["containers"][-1])) if not side}
    for row in sorted(presence, key=lambda r: bool(r["eventBindings"][0])):
        before, after = row["eventBindings"]
        bodies = row["containers"]
        for side, body in ((before, bodies[0]), (after, bodies[-1])):
            if len(side) != 1 or not empty:
                continue
            (name, handler), = side
            if events[name]["status"] != "unproven":
                continue
            if body in empty or (not before and row["status"] == "no_storage_change"):
                events[name] = dict(status="ignored")
                # The probe table has no data source, the probe form no main
                # attribute. Some names dropped here are stored by UUID.
                if row["hostKind"] in ("Table", "Form"):
                    events[name]["needsContext"] = True
                continue
            tree = fo.parse_brace_ast(body)
            hits = [(path, node) for path, node in walk(tree)
                    if isinstance(node, list) and fo.BraceString(handler) in node]
            if len(hits) == 1:
                (path, node), = hits
                events[name] = dict(status="stored", listPath=path, wire=subtree(node))

    # A failed trial does not invalidate independent storage evidence.
    for row in rows:
        status = row["status"]
        if status in ("refused", "control_refused", "native_error"):
            for name in row["eventNames"]:
                if events[name]["status"] in ("unproven", "refused"):
                    events[name]["status"] = "native_error" if status == "native_error" else "refused"
    for row in usable:
        if row["feature"] != EVENT_HANDLER or row.get("normalized"):
            continue
        before, after = row["eventBindings"]
        changed = [(name, old, new) for name, old in before for key, new in after
                   if key == name and old != new]
        if len(changed) != 1:
            continue
        name, old, new = changed[0]
        event = events[name]
        wires = [subtree(fo.BraceString(v)) for v in (old, new)]
        paths = [d["path"] for d in row["diffs"] if [d["control"], d["probe"]] == wires]
        if len(paths) == 1 and paths[0].rsplit("[", 1)[0] == event.get("listPath"):
            event.update(handlerSlot=paths[0], handlerWires=wires)
            if len(before) > 1:
                event["handlerContext"] = [key for key, _ in before]
    return events


def apply_place(record, spec):
    places = spec["place"].get(record["hostKind"], [])
    record.update(place=places, note=spec["note"])
    regions = {}
    for label, row in record["probes"].items():
        for trial in (row, *row.get("attempts", [])):
            paths = [bag_key(d) for d in trial.get("bagDiffs", [])]
            for edit in trial.get("diffs", []):
                path = edit["path"]
                # An inline region is reported against its parent list.
                if spec.get("regionStart") and edit.get("kind") == "region":
                    if edit["slide"] == [edit["start"]] * 2:
                        path += f"[{edit['start']}]"
                        if trial is row:
                            regions[label] = edit
                paths.append(path)
            for path in paths:
                if not any(path == p or path.startswith((p + "[", p + ".")) for p in places):
                    return f"{label}: change outside declared place at {path or 'record root'}"
            if trial.get("outsideRecord"):
                return f"{label}: change outside record at " + trial["outsideRecord"][0]["path"]
    if record["status"] in ("measured", "multi_slot", "measured_container"):
        record["status"] = record["summary"] = "measured_container"
        if len(places) == 1:
            record["containerSlot"], = places
        if regions:
            record["containerControl"] = next(iter(regions.values()))["control"]
            record["containerValues"] = {k: d["probe"] for k, d in regions.items()}


def assemble(info, rows, plan=None, scene=None):
    groups, orders = {}, {}
    missing = {r["hostKind"]: r for r in rows if r.get("hostCheck") or r["status"] == "host_not_stored"}
    for row in rows:
        host = row["hostKind"]
        if host in missing or row["feature"] in ELEMENT_TYPES:
            continue
        groups.setdefault((host, row["feature"]), []).append(row)
        if "tagOrder" in row:
            orders.setdefault(host, []).append(row["tagOrder"])
            if scene and row.get("control", {}).get("tagOrder"):
                # A removal probe lacks the tag that only its control carries.
                orders[host].append(row["control"]["tagOrder"])
    aliases = {(h, k): keys for h, k, keys in measurements(plan)} if plan else {}
    # A declaration may have no direct trial, including in earlier archives.
    concrete = {}
    for k, spec in (plan or {}).items():
        cls = k.split(".")[0]
        if cls == "GeographicalMapFieldExtInfo":
            concrete["GeographicalSchemaField", spec["xmlTag"]] = k
        elif cls not in SHARED and spec["account"] == "phase0" and not spec["hosts"]:
            concrete[fo.XCORE_CLASS_TO_HOST.get(cls), spec["xmlTag"]] = k
    event_rows = {}
    for row in rows:
        if "eventBindings" in row:
            event_rows.setdefault(row["hostKind"], []).append(row)
    events = {host: event_evidence(group) for host, group in event_rows.items()}
    records = list(missing.values())
    for (host, key), group in sorted(groups.items()):
        if plan and (host, key) not in aliases:
            if key not in plan or host not in plan[key]["hosts"]:
                raise ValueError("observation outside inventory")
            continue
        rec = summarize(group)
        if plan and "place" in plan[key]:
            if conflict := apply_place(rec, plan[key]):
                rec.update(status="ambiguous", reason=conflict)
                rec.pop("summary", None)
                rec.pop("bagKeyFeatures", None)
        if key != "Decoration.formatted" or rec["xmlTag"] == "Title":
            rec["xmlTag"] += FACETS.get(key, "")
        rec["features"] = dict.fromkeys(aliases.get((host, key), [key]), "alias")
        owner = concrete.get((host, plan[key]["xmlTag"])) if plan else None
        if owner or ownership(key, host) < 3:
            rec["features"][owner or key] = "owner"
        if owner and owner != key:
            rec.update(feature=owner, modelType=plan[owner]["modelType"], trialFeature=key)
        if "eventNamesTried" in rec and host in events:
            rec["events"] = {name: events[host][name] for name in rec["eventNamesTried"]}
            if (key == EVENT_NAME and (host, EVENT_COLLECTION) in aliases
                    and (host, EVENT_COLLECTION) not in groups):
                records.append(dict(rec, feature=EVENT_COLLECTION, trialFeature=key,
                                    modelType=plan[EVENT_COLLECTION]["modelType"], xmlTag="Events",
                                    features={EVENT_COLLECTION: "owner"}))
        records.append(rec)
    # The reader's number -> property table: one bag key names the feature that
    # moved it, per host, and only where a measured probe moved it.
    bag_keys = {}
    for record in records:
        for key, feature in record.pop("bagKeyFeatures", {}).items():
            bag_keys.setdefault(record["hostKind"], {}).setdefault(key, set()).add(feature)
    bag_key_features = {
        host: {key: sorted(features)[0] if len(features) == 1 else sorted(features)
               for key, features in sorted(keys.items())}
        for host, keys in sorted(bag_keys.items())}
    # A stage 1 report has no scene to ask for the table, so it appears there
    # only when a bag probe proved something; a scene always publishes it.
    result = dict(info, records=records, stats=Counter(r["status"] for r in records),
                  pathBase=scene_module().path_base(scene),
                  insertionPoints=insertion_points(records),
                  canonicalTagOrders={h: fo.merge_tag_orders(seq) for h, seq in orders.items()})
    if bag_key_features or scene:
        result["bagKeyFeatures"] = bag_key_features
    return result


def classify_omissions(platforms):
    def tags(rec):
        owners = [key for key, role in rec["features"].items() if role == "owner"]
        return {(key, shape + FACETS.get(key, "")) for key in owners or rec["features"]
                for shape in rec["shapesTried"]}

    stored = {}
    exported = set()
    for build_id, platform in enumerate(platforms):
        for rec in platform["records"]:
            host = rec["hostKind"]
            probes = rec.get("probes", {}).values()
            for row in probes:
                for side in (row, row.get("control", {})):
                    exported.update((host, n) for n in side.get("exportedEvents", ()))
            # Only a probe that succeeded on its own proves storage. A probe row
            # stands for its last attempt; earlier attempts in `attempts` feed
            # the shape list only. `measured` and `region` carry edits, while
            # `no_storage_change` has none. `ambiguous` keeps partial edits (an
            # export failure or overlapping calibration noise), and `refused`,
            # `control_refused`, `native_error` and `not_probed` never edit
            # storage, so none of them may serve as proof.
            if any((row.get("diffs") or row.get("bagDiffs")) and row["status"] in SUCCESSFUL for row in probes):
                for key, role in rec["features"].items():
                    if role == "owner":
                        stored.setdefault((key, rec["xmlTag"]), set()).add((host, build_id))
    for build_id, platform in enumerate(platforms):
        platform["comparisonBuilds"] = [p.get("platform") for p in platforms if p is not platform]
        if not platform["comparisonBuilds"]:
            platform["comparisonNote"] = "Single build: absent_in_build remains shape_unproven."
        for rec in platform["records"]:
            if rec["status"] == "shape_unproven":
                if "eventNamesTried" in rec:
                    names = rec["eventNamesTried"]
                    if not names or any((rec["hostKind"], n) not in exported for n in names):
                        rec["reason"] = "event names tried: " + ", ".join(names)
                        continue
                witnesses = {pair for tag in tags(rec) for pair in stored.get(tag, ())}
                if any(h == rec["hostKind"] and b != build_id for h, b in witnesses):
                    rec["status"] = "absent_in_build"
                elif any(h != rec["hostKind"] for h, _ in witnesses):
                    rec["status"] = "not_applicable_to_host"
        platform["stats"] = Counter(r["status"] for r in platform["records"])


def result_file(work, info):
    return work / f"form-oracle-rest-{info['platform']}.json"


def report_scene(path):
    """The scene a published report names, or None for a stage 1 report."""
    scenes = {row.get("scene") for row in read(path).get("features", {}).values()
              if row.get("account") == "scene"}
    if len(scenes) > 1:
        raise ValueError(f"mixed scenes in {path.name}")
    return next(iter(scenes), None)


def reconstruct(directory):
    archive = Archive(directory)
    index, names = collection_index(directory)
    noise = archive.load(index["noise"])
    for base in noise.values():
        for cal in (base, *base["byControl"].values()):
            if cal["status"] == "accepted":
                cal.update(noise_observation([archive.text(d) for d in cal["bodySha256"]]))
    groups, controls = {}, {}
    checks = {host: archive.restore(item) for host, item in index.get("hostChecks", {}).items()}
    for name, digest in index["pairs"].items():
        history = []
        for entry in archive.load(digest):
            case, control, variant, error = archive.unpack(entry)
            if names[name] != [case.key, case.host, case.label] or name != case.name:
                raise ValueError("mismatched evidence index")
            # Earlier collections contain paired controls instead of host checks.
            if case.host in CHECK_HOSTS and control and case.host not in checks:
                checks[case.host] = control
            controls[fo.sha256_text(case.control)] = case.control
            history.append(evaluate(noise, case, control, variant, error))
        if not history:
            raise ValueError("empty evidence")
        groups.setdefault((case.host, case.key), []).append(history)
    rows = []
    for histories in groups.values():
        # Every attempted shape is measured again. An untried fallback
        # cannot be inferred when the reader changes.
        for chosen in zip(*histories, strict=True):
            decided = shape_state(chosen)
            if decided:
                break
        if chosen[0]["shapeEvidence"] == "candidate":
            for row, history in zip(chosen, histories, strict=True):
                finish_shape(row, [attempt_details(r) for r in history], decided)
        rows.extend(chosen)
    # Old archives identify the hung host in guard rows and preserve the
    # corresponding timeout pair, including any successfully read control.
    sides = {(r["feature"], r["hostKind"]): r["hungSide"] for r in rows if r.get("stage") == "timeout"}
    for row in rows:
        if "hungHost" in row and "hungSide" not in row:
            row["hungSide"] = sides.get((row["feature"], row["hungHost"]), "unknown")
    for host, item in sorted(checks.items()):
        if "message" in item:
            stage = item.get("stage")
            failure = dict(item, hostKind=host, hostCheck=True,
                           status="native_error" if stage else "control_refused",
                           reasonClass=stage or reason_class(item["message"]))
            if stage == "timeout":
                failure["hungSide"] = "control"
            rows.append(failure)
        # A cell absent on a build keeps the body that proves it, and no export.
        elif "exported_xml" in item and host_missing(host, item):
            rows.append(dict(hostKind=host, status="host_not_stored",
                             controlBodySha256=fo.sha256_text(item["raw_body"]),
                             exportSha256=fo.sha256_text(item["exported_xml"])))
    return rows, noise, controls


def slim_element(element):
    node = dict(tag=element.tag, attributes=element.attrib, text=element.text,
                children=[slim_element(child) for child in element])
    if element.tail is not None:
        node["tail"] = element.tail
    return node


def slim_value(value):
    if value.startswith("<"):
        return slim_element(ET.fromstring(value))
    return value


def slim_record(record):
    compact = {k: v for k, v in record.items() if k not in ("probes", "attempts")}
    if "normalized" in record:
        compact["normalized"] = [
            dict(supplied=slim_value(before), exported=slim_value(after))
            for before, after in sorted(record["normalized"].items())
        ]
    if "message" in record:
        # Native diagnostics cite relative source files with backslashes.
        # A failed host check keeps one string, a summary keeps a list.
        message = record["message"]
        texts = [message] if isinstance(message, str) else message
        compact["message"] = [text.replace("\\", "/") for text in texts]
    if "typeChanges" in record:
        compact["typeChanges"] = {
            label: [dict(edit, path=edit["path"].removeprefix("/").replace("]/", "].")) for edit in edits]
            for label, edits in record["typeChanges"].items()
        }
    counts, refusals = Counter(), Counter()
    for label, row in record.get("probes", {}).items():
        for trial in row.get("attempts", [row]):
            status = trial["status"]
            if status == "no_storage_change" and trial.get("xmlExport") == "omitted":
                status = "ignored"
            counts[status] += 1
            if status in ("refused", "control_refused"):
                refusals[trial["reasonClass"]] += 1
        if row.get("normalized") and row.get("bagDiffs"):
            compact.setdefault("normalizedBagDiffs", {})[label] = row["bagDiffs"]
        # A rewritten literal is not accepted, so its probe is absent from the
        # wire maps; beside accepted measurements the record status stays
        # measured or multi_slot and the edits would be lost with the probes.
        rewritten = "normalized" in row
        mixed = rewritten and record["status"] not in ("region", "normalized")
        if record["status"] in ("region", "normalized") or mixed:
            # A normalized record keeps every edit, a region record only
            # structural ones, and a rewritten probe all of its own edits.
            every_edit = record["status"] == "normalized" or mixed
            for field, base in (("diffs", "record"), ("outsideRecord", "envelope")):
                for edit in row.get(field, []):
                    if "kind" not in edit and not every_edit:
                        continue
                    region = dict(edit, base=base)
                    if edit.get("kind") == "replacement":
                        parent, index = edit["path"].rsplit("[", 1)
                        region.update(path=parent, start=int(index[:-1]), controlLength=1, probeLength=1)
                    compact.setdefault("regions", {}).setdefault(label, []).append(region)
    if counts:
        compact["attemptCounts"] = counts
    if refusals:
        compact["refusalClasses"] = refusals
    if record["status"] == "region" and not compact.get("regions"):
        raise ValueError("region without coordinates")
    return compact


def build(work, meta, out, additional=()):
    if out.is_symlink() or (out.exists() and not out.is_dir()):
        raise ValueError("expected an output directory")
    if (additional or out.resolve() != work.resolve()) and os.path.lexists(out / MARKER):
        raise ValueError("output is another work directory")
    builder = sources(meta.get("scene"))
    # Every collection of one build names the same scene, and every report it
    # would write keeps its own: nothing is published before that holds.
    collections = [meta]
    for source in additional:
        prepare(source, 0, create=False)
        collections.append(read(source / "manifest.json"))
    for source, inputs in zip(additional, collections[1:]):
        if inputs.get("scene") != meta.get("scene"):
            raise ValueError(f"{source.name} is the collection of "
                             f"{inputs.get('scene') or 'stage 1'}, "
                             f"not of {meta.get('scene') or 'stage 1'}")
    for inputs in collections:
        for info in inputs["platforms"]:
            for target in (result_file(out, info), out / f"slim-{info['platform']}.json"):
                if not target.exists():
                    continue
                held = report_scene(target)
                if held != inputs.get("scene"):
                    raise ValueError(f"{target.name} is the report of {held or 'stage 1'}, "
                                     f"not of {inputs.get('scene') or 'stage 1'}")
    # The directory says whose reports it holds: its manifest is not replaced
    # by a build of another scene either.
    if out.resolve() != work.resolve() and (out / "manifest.json").exists():
        manifest = read(out / "manifest.json")
        # A build of several collections lists their manifests.
        held = manifest.get("collections", [manifest])[0].get("scene")
        if held != meta.get("scene"):
            raise ValueError(f"the output directory holds the reports of "
                             f"{held or 'stage 1'}, not of {meta.get('scene') or 'stage 1'}")
    summary = ["# Managed form measurements", "", f"Catalogue features: {len(meta['inventory'])}", ""]
    reports, manifests = {}, []
    for source, inputs in zip((work, *additional), collections):
        prepare(source, 0, create=False)
        if inputs.get("evidenceVersion") != 1:
            raise ValueError("collection lacks portable evidence")
        manifests.append(inputs)
        enum_sources = inputs["enumSources"]
        # Old collections used a glob that fails the portable path check.
        # Keep the archived manifest intact and cite the two fixtures in reports.
        if (inputs.get("scene") and enum_sources.get("StandardPeriod") ==
                "fixtures: tests/fixtures/**/Form.xml v8:StandardPeriodVariant"):
            enum_sources = dict(enum_sources, StandardPeriod=scene_module().FALLBACK_DOMAINS["StandardPeriod"][1])
        for info in inputs["platforms"]:
            version = info["platform"]
            profile(version + ":" + info["xmlVersion"], source)
            if version in reports:
                raise ValueError("duplicate build")
            rows, noise, controls = reconstruct(source / version)
            inventory = inputs["inventory"]
            count = sum("feature" in r for r in rows)
            if inputs.get("scene") == "extension":
                # Widths test for an additional mark across the entire envelope.
                # Keep this evidence separate from the ordinary width records.
                extension = scene_module().extension
                # This evidence is published, and compact reports carry no XML text.
                drop = ("containers", "containerNoise", "xml")
                probes = {r["feature"]: {k: v for k, v in r.items() if k not in drop}
                          for r in rows if r["feature"] in extension.WIDTHS}
                rows = [r for r in rows if r["feature"] not in extension.WIDTHS]
                inventory = {**inventory, **extension.declarations(inventory, probes)}
                info = dict(info, adoptedPropertyProbes=probes)
            if inputs.get("scene"):
                inventory = scene_module().with_places(inventory)
            platform = assemble(info, rows, inventory, inputs.get("scene"))
            event_index = source / version / "events" / "index.json"
            if event_index.exists():
                platform["eventSources"] = read(event_index)["sources"]
            platform["noise"] = noise
            platform["probeCount"] = count
            for record in platform["records"]:
                kind = record.get("modelType")
                if kind in enum_sources:
                    record["enumSource"] = enum_sources[kind]
                    if kind in inputs["literalSources"]:
                        record["literalSources"] = inputs["literalSources"][kind]
            reports[version] = dict(schemaVersion=5, features=inventory, platforms=[platform],
                                    provenance=inputs["sources"], builder=builder, controls=controls,
                                    enumSources=enum_sources, enumDomains=inputs["enums"],
                                    literalSources=inputs["literalSources"])
    classify_omissions([r["platforms"][0] for r in reports.values()])
    if out.resolve() != work.resolve():
        out.mkdir(parents=True, exist_ok=True)
    for version, report in reports.items():
        platform, = report["platforms"]
        slim = {k: v for k, v in platform.items() if k != "noise"}
        slim["records"] = [slim_record(r) for r in platform["records"]]
        compact = {k: v for k, v in report.items() if k not in ("controls", "platforms")}
        save(result_file(out, platform), report)
        save(out / f"slim-{version}.json", dict(compact, platforms=[slim], source=dict(
            product="1C:Enterprise ibcmd", release=version,
            derivation="clean-room black-box differential measurement via native ibcmd "
                       "using synthetic Form.xcore-derived XML probes")))
        summary.extend(["## " + version, "", f"Probes: {platform['probeCount']}", ""])
        summary.extend(f"- {k}: {n}" for k, n in sorted(platform["stats"].items()))
        summary.append("")
    manifest_file = "build-manifest.json" if out.resolve() == work.resolve() else "manifest.json"
    provenance = dict(collections=manifests) if additional else meta
    save(out / manifest_file, dict(provenance, builder=builder))
    (out / "summary.md").write_bytes("\n".join(summary).encode())


def build_verdict(row, version):
    """Apply a verdict that differs by build family to one plan row."""
    verdicts = row.get("verdicts")
    if verdicts is None:
        return row
    family = ".".join(version.split(".")[:2])
    verdict = verdicts.get(family)
    if verdict is None:
        raise ValueError(f"no verdict for build {version}")
    return dict({k: v for k, v in row.items() if k != "verdicts"}, **verdict)


def pair_names(pairs):
    """Readable feature/host pairs of a scene report."""
    return ", ".join(sorted(f"{key} on {host}" for key, host in pairs))


def merge_scenes(folders, out):
    files = [{p.name for p in folder.glob("slim-*.json")} for folder in folders]
    if not files[0] or any(names != files[0] for names in files):
        raise ValueError("expected the same nonempty set of builds in every results directory")
    catalogue = inventory()
    plan = scene_module().plan(catalogue, "all")
    # A scene row and a row with a verdict are the stage 2 features. A row the
    # extension scene declares joins them when that scene is merged.
    published = ("scene", *scene_module().VERDICTS)
    original = {k: plan[k] for k in catalogue if plan[k]["account"] in published}
    allowed = set(scene_module().SCENES) - {"all"}
    required = allowed - {"extension"}
    stored = ("measured", "measured_export", "measured_place", "measured_bag",
              "measured_container", "multi_slot")
    fields = ("platform", "xmlVersion", "ibcmdSha256", "compatibilityMode")
    reports = {}
    for filename in sorted(files[0]):
        version = filename[len("slim-"):-len(".json")]
        stage2 = {k: build_verdict(row, version) for k, row in original.items()}
        inputs = [read(folder / filename) for folder in folders]
        first = inputs[0]
        source = first["source"]
        if source["release"] != version or not all(source[k].strip() for k in ("product", "derivation")):
            raise ValueError(f"invalid source for build {version}")
        facts = {k: first["platforms"][0][k] for k in fields}
        profile(version + ":" + facts["xmlVersion"], folders[0])
        scenes, features = {}, {}
        for report in inputs:
            platform, = report["platforms"]
            if (platform["platform"] != version or any(platform[k] != facts[k] for k in fields)
                    or report["schemaVersion"] != first["schemaVersion"] or report["source"] != source):
                raise ValueError(f"inconsistent build facts for {version}")
            names = {row["scene"] for row in report["features"].values() if row["account"] == "scene"}
            if len(names) != 1 or not names <= allowed or names & scenes.keys():
                raise ValueError(f"expected one distinct scene per directory for {version}")
            name, = names
            scene = {k: platform[k] for k in ("pathBase", "insertionPoints", "bagKeyFeatures", "stats", "records")}
            # The declared place and its note describe the builds that have the cell.
            scene["records"] = [{k: v for k, v in record.items() if k not in ("place", "note")}
                                if record["status"] == "absent" else record for record in scene["records"]]
            if name == "extension":
                probes = scene["adoptedPropertyProbes"] = platform.get("adoptedPropertyProbes", {})
                stage2.update(scene_module().with_places(scene_module().extension.declarations(catalogue, probes)))
            # Every declared feature of the scene is measured on every host it
            # declares, once: a record of another host cannot stand in for a
            # missing one.
            declared = {(key, host) for key, row in stage2.items()
                        if row.get("scene") == name for host in row.get("hosts", ())}
            seen = Counter((record.get("feature"), record["hostKind"]) for record in scene["records"])
            if set(seen) != declared or any(count != 1 for count in seen.values()):
                faults = []
                if missing := declared - set(seen):
                    faults.append("missing record " + pair_names(missing))
                if repeated := {pair for pair, count in seen.items() if count != 1}:
                    faults.append("repeated record " + pair_names(repeated))
                if outside := set(seen) - declared:
                    faults.append("record outside the declared features " + pair_names(outside))
                raise ValueError(f"scene {name} in {version}: " + "; ".join(faults))
            scenes[name] = dict(scene, provenance=report["provenance"])
            for record in scene["records"]:
                key, status = record["feature"], record["status"]
                if stage2.get(key, {}).get("scene") != name:
                    raise ValueError(f"feature {key} outside its scene in {version}: {name}")
                # A feature counts as measured when one of its hosts stores it.
                # The records keep the status of every host.
                if key in features and (status not in stored or features[key]["status"] in stored):
                    continue
                row = features[key] = dict(stage2[key], status=status)
                if status == "absent":
                    # The build has no such record: a place measured elsewhere
                    # and the storage note do not describe this body.
                    row.pop("place", None)
                    row.pop("note", None)
                if status not in stored:
                    row["reason"] = (record.get("reason") or " | ".join(record.get("message", []))
                                     or ", ".join(f"{n} {s}" for s, n in record.get("attemptCounts", {}).items()))
                    if not row["reason"]:
                        raise ValueError(f"missing reason for feature {key} in {version}")
        if not required <= scenes.keys():
            raise ValueError(f"missing scenes for {version}: {sorted(required - scenes.keys())}")
        for key, row in stage2.items():
            if key not in features:
                if not row.get("reason") or row["reason"] == "stage 2":
                    raise ValueError(f"missing record for feature {key} in {version}")
                features[key] = row
        reports[version] = dict(schemaVersion=first["schemaVersion"], source=source, features=features,
                                platforms=[dict(facts, scenes=scenes)])
    out.mkdir(parents=True, exist_ok=True)
    for version, report in reports.items():
        save(out / f"form-oracle-scenes-{version}.json", report)


def sample(records):
    """Select at least one twentieth of both host pairs and distinct features."""
    measured = [(r["hostKind"], r.get("trialFeature", r["feature"])) for r in records
                if r["status"] in ("measured", "multi_slot", "region", "measured_container")]
    if not measured:
        raise ValueError("no measurements to verify")
    ranked = sorted(measured, key=lambda pair: fo.sha256_text("/".join(pair)))
    chosen = set(ranked[:max(10, (len(ranked) + 19) // 20)])
    hosts, features = set(), set()
    minimum = max(30, (len({k for _, k in measured}) + 19) // 20)
    for host, key in ranked:
        if host not in hosts or key not in features and len(features) < minimum:
            chosen.add((host, key))
            hosts.add(host)
            features.add(key)
    return chosen


def reference_cases(platform):
    by_host = {}
    for cls, features in sorted(platform["properties"].items()):
        for name, row in sorted(features.items()):
            if row.get("summary") in ("measured_slot", "unchanged_or_default"):
                by_host.setdefault(row["hostKind"], []).append((cls + "." + name, row))
    selected = {}
    while len(selected) < 60:
        if not any(by_host.values()):
            raise ValueError("insufficient phase 0 measurements")
        for group in by_host.values():
            if group:
                key, row = group.pop(0)
                selected[key] = row
                if len(selected) == 60:
                    break
    # Successful measurements alone do not exercise the refusal comparison.
    refused = set()
    for cls, features in sorted(platform["properties"].items()):
        for name, row in sorted(features.items()):
            if row.get("summary") == "rejected_by_platform" and row["hostKind"] not in refused:
                selected[cls + "." + name] = row
                refused.add(row["hostKind"])
    cases = []
    version = platform["xmlVersion"]
    for key, row in selected.items():
        host, tag, kind = row["hostKind"], row["xmlTag"], row["modelType"]
        literals = [label[5:] for label in row["probes"] if label.startswith("enum_")]
        template = TEMPLATES.get(host, "")
        control = fo.wrap_form_xml(version, child_items=template)
        for label, xml in fo.synthesize_probe_xml_values(tag, kind, {kind: literals}):
            props, child = fo.insert_prop_into_host(host, template, xml)
            variant = fo.wrap_form_xml(version, props, child)
            cases.append(Case(key, host, kind, tag, label, xml, control, variant))
    return selected, cases


def comparable(row, noise):
    # Raw body hashes include calibrated volatility. Retain every stable
    # difference, including changes outside the matched record.
    ignored = {"message", "noise", "containers", "containerNoise", "attempts"}
    if noise:
        ignored.update(("bodySha256", "controlBodySha256"))
    if isinstance(row, list):
        return [comparable(item, noise) for item in row]
    if isinstance(row, dict):
        return {k: comparable(v, noise) for k, v in row.items() if k not in ignored}
    return row


def difference_kind(case, expected, actual):
    for field in ("status", "reasonClass"):
        if expected.get(field) != actual.get(field):
            return field
    if expected.get("diffs") != actual.get("diffs"):
        if case.kind in ("Command", "AbstractDataPath", "FormItem", "FunctionalOption",
                         "FormTypeLink", "FormChoiceParameterLink", "TypeDescription") or any(
                fo.UUID_RE.fullmatch(d[k]) for row in (expected, actual)
                for d in row.get("diffs", []) for k in ("control", "probe")):
            return "reference_representation"
        return "storage"
    return "observation"


def reference_difference(case, expected, actual):
    status = {"no_storage_change": "unchanged", "refused": "rejected_by_platform"}
    prior = dict(expected)
    current = dict(status=status.get(actual["status"], actual["status"]))
    if "error" in prior:
        prior.setdefault("reasonClass", reason_class(prior.pop("error")))
    if "reasonClass" in actual:
        current["reasonClass"] = actual["reasonClass"]
    if "diffs" in actual:
        value = next(iter(actual.get("xmlValues", [])), None)
        if value and value.startswith("<"):
            node = ET.fromstring(value)
            if (node.text or "").strip():
                value = node.text.strip()
        current.update(xmlExport=actual.get("xmlExport"), xmlValue=value, diffs=actual["diffs"])
    if actual.get("outsideRecord"):
        current["outsideRecord"] = actual["outsideRecord"]
    if current == prior:
        return None
    return dict(feature=case.key, hostKind=case.host, label=case.label,
                kind=difference_kind(case, prior, current), expected=prior, observed=current)


def replay_case(case, expected):
    # The accepted representation was established across the full domain.
    # A replay of a single omitted value cannot rediscover it.
    for v in (case, *case.alternatives):
        if (fo.sha256_text(v.variant) == expected["inputSha256"] and
                fo.sha256_text(v.control) == expected["controlSha256"]):
            return replace(v, alternatives=(), selected=True)
    raise ValueError("unknown replay inputs")


def replay_batches(cases, isolated):
    # Prefer small domains on busy hosts for the independent replays.
    loads = Counter(c.host for c in cases)
    groups = sorted(families(cases), key=lambda g: (len(g), -loads[g[0].host], g[0].name))
    solo, selected, remaining = [], set(), []
    for group in groups:
        key = group[0].key
        if len(selected) < isolated and key not in selected:
            selected.add(key)
            solo.extend([c] for c in group)
        else:
            remaining.extend(group)

    packed = []
    for c in sorted(remaining, key=lambda c: (-loads[c.host], c.name)):
        for batch in packed:
            if ((batch[0].kind == "FunctionalOption") == (c.kind == "FunctionalOption")
                    and all(p.host != c.host and p.key != c.key for p in batch)):
                batch.append(c)
                break
        else:
            packed.append([c])
    return solo + packed


def replay(session, cases, directory, isolated, retry_errors):
    directory.mkdir(exist_ok=True)
    for i, batch in enumerate(replay_batches(cases, isolated)):
        try:
            rows = collect(session, batch, directory / str(i), len(batch), retry_errors=retry_errors)
        except VerificationLimit:
            # Later batches can already be complete on a resumed run.
            continue
        yield from zip(batch, rows, strict=True)


def coverage(cases, completed):
    skipped = [dict(feature=c.key, hostKind=c.host, label=c.label) for c in cases if c.name not in completed]
    return dict(planned=len(cases), probes=len(completed), skipped=skipped)


def compare_reference(session, reference, directory, retry_errors=False):
    selected, cases = reference_cases(reference)
    differences = []
    directory.mkdir(exist_ok=True)
    completed = set()
    try:
        load_calibration(session, cases, directory, retry_errors)
    except VerificationLimit:
        return dict(features=[], differences=[], **coverage(cases, completed))
    for case, actual in replay(session, cases, directory, 0, retry_errors):
        completed.add(case.name)
        expected = selected[case.key]["probes"][case.label]
        delta = reference_difference(case, expected, actual)
        if delta:
            differences.append(delta)
    remaining = {c.key for c in cases if c.name not in completed}
    return dict(features=sorted(selected.keys() - remaining), differences=differences, **coverage(cases, completed))


def verify(args, meta, plan):
    reference = read(MATRIX)["platforms"][0]
    checks = []
    failed = False
    for info in meta["platforms"]:
        file = result_file(args.work, info)
        report = read(file)
        platform, = report["platforms"]
        if any(platform[k] != v for k, v in info.items()):
            raise ValueError("verification build mismatch")
        directory = args.work / info["platform"] / ("verify-" + fo.sha256_file(file))
        directory.mkdir(exist_ok=True)
        session = open_session(args, info)
        try:
            counter = directory.parent / "calls.json"
            session.meter(directory / "calls.json", read(counter))
            if args.retry_errors:
                session.retry_timeouts()
            session.noise = platform["noise"]
            chosen = sample(platform["records"])
            records = {(r["hostKind"], r.get("trialFeature", r["feature"])): r
                       for r in platform["records"] if "feature" in r}
            differences = []
            cases = [replay_case(c, records[c.host, c.key]["probes"][c.label])
                     for c in generate(plan, info["xmlVersion"], meta["enums"])
                     if c.tag != "Events" and (c.host, c.key) in chosen]
            # Earlier event schedules used different labels and mixed bindings.
            # Replay the recorded XML after checking both digests.
            for host, key in sorted(chosen):
                rec = records[host, key]
                if "eventNamesTried" not in rec:
                    continue
                for label, row in rec["probes"].items():
                    variant = render(key, host, info["xmlVersion"], "Events", row["modelType"], row["xml"])
                    case = Case(key, host, row["modelType"], "Events", label, row["xml"],
                                report["controls"][row["controlSha256"]], variant)
                    cases.append(replay_case(case, row))
            completed = set()
            for case, actual in replay(session, cases, directory / "sample", 30, args.retry_errors):
                completed.add(case.name)
                domain = records[case.host, case.key]["probes"]
                expected = domain[case.label]
                actual = classify_refusal(actual, domain.values())
                paths = calibration_for(session.noise, case.host, actual["controlSha256"])["paths"]
                if comparable(expected, paths) != comparable(actual, paths):
                    differences.append(dict(feature=case.key, hostKind=case.host, label=case.label,
                                            kind=difference_kind(case, expected, actual),
                                            expected=expected, observed=actual))
            remaining = {(c.host, c.key) for c in cases if c.name not in completed}
            result = dict(platform=info["platform"], sample=sorted(chosen - remaining),
                          differences=differences, **coverage(cases, completed))
            failed |= bool(differences or result["skipped"])
            if info["platform"] == reference["platform"]:
                result["phase0"] = compare_reference(session, reference, directory / "phase0", args.retry_errors)
                failed |= bool(result["phase0"]["differences"] or result["phase0"]["skipped"])
            checks.append(result)
        finally:
            session.close()
            args.cleanup_limit = session.cleanup_limit
            print(info["platform"], session.calls, "verification calls")
    save(args.work / "verify.json", checks)
    return int(failed)


def families(cases):
    groups = {}
    for c in cases:
        groups.setdefault((c.key, c.host), []).append(c)
    return list(groups.values())


def pilot_cases(cases):
    """Exercise two values of the same property in one representative host."""
    chosen = {}
    for group in families(cases):
        case = group[0]
        family = case.key.split(".")[0]
        preferred = ("Table" if family in ("AdditionContainer", "CommandBarHolder")
                     else fo.XCORE_CLASS_TO_HOST.get(family, "InputField"))
        rank = (len(group) < 2, case.host != preferred, case.evidence != "repository", case.key)
        key = family, case.kind
        if key not in chosen or rank < chosen[key][0]:
            chosen[key] = rank, group[:2]
    return [case for _, (_, group) in sorted(chosen.items()) for case in group]


def pilot(args, meta, plan):
    info, = meta["platforms"]
    cases = generate(plan, info["xmlVersion"], meta["enums"])
    selected = pilot_cases(cases)
    session = open_session(args, info)
    session.limit = args.max_calls
    session.evidence = Path(tempfile.mkdtemp(prefix="pilot-", dir=args.work))
    report = dict(manifest=meta, rows=[], names={c.name: [c.key, c.host, c.label] for c in selected})
    print("family\ttype\thost\tstatus\treason\tmessage\tseconds/call")

    def show(family, kind, host, row, seconds):
        reason = row.get("reason", row.get("reasonClass", ""))
        details = row.get("probes", {"control": row}).values()
        message = " | ".join(str(d.get("message", d.get("xmlExport", "")))
                             for value in details for d in value.get("attempts", [value]))
        print(f"{family}\t{kind}\t{host}\t{row['status']}\t{reason}\t"
              f"{' '.join(message.split())}\t{seconds:.3f}", flush=True)

    try:
        controls = calibrate(session, cases)
        report["noise"] = controls
        for host, control in controls.items():
            show("control", "-", host, control, session.seconds / max(1, session.calls))
        for chunk in batches(selected, args.batch_size, together=True):
            calls, seconds = session.calls, session.seconds
            rows = list(paired(session, chunk))
            report["rows"].extend(rows)
            mean = (session.seconds - seconds) / max(1, session.calls - calls)
            for result in assemble(info, rows)["records"]:
                show(result["feature"].split(".")[0], result["modelType"], result["hostKind"], result, mean)
    finally:
        session.close()
        report.update(calls=session.calls, exhausted=session.exhausted)
        save(session.evidence / "report.json", report)
        print(info["platform"], session.calls, "pilot calls")
    return int(session.exhausted)


def call_estimate(cases, size):
    # Two calibration configurations, then a control and variant for each
    # isolated trial and each batch per metadata context. Charge an additional
    # control round when a fallback changes the nested baseline.
    initial, fallback = 6 * len({c.kind == "FunctionalOption" for c in cases}), 0
    initial += 6 * len(representatives(cases))
    for chunk in batches(cases, size):
        initial += 6 * len({c.kind == "FunctionalOption" for c in chunk})
        fallback += 3 * len({c.kind == "FunctionalOption" for c in chunk if c.alternatives})
        if any(v.control != c.control for c in chunk for v in c.alternatives):
            fallback += 3
    return initial, fallback


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(required=True, dest="action")
    for action in ("plan", "pilot", "run", "build", "verify", "events"):
        cmd = commands.add_parser(action)
        if action != "plan":
            cmd.add_argument("--work", type=Path, required=True, nargs="+" if action == "build" else None)
        if action == "events":
            cmd.add_argument("--plan-only", action="store_true")
        if action in ("run", "verify", "pilot", "events"):
            cmd.add_argument("--ibcmd-root", type=Path, required=action != "events")
            cmd.add_argument("--min-free-gb", type=int, default=5)
            cmd.add_argument("--timeout", type=int, default=60)
        if action == "build":
            cmd.add_argument("--out", type=Path)
        if action == "run":
            cmd.add_argument("--isolation-from", type=Path, help="prior work directory or isolation.json")
        if action == "pilot":
            cmd.add_argument("--max-calls", type=int, default=150)
        if action in ("run", "verify", "events"):
            cmd.add_argument("--retry-errors", action="store_true")
        if action in ("plan", "run", "pilot"):
            cmd.add_argument("--batch-size", type=int, default=300 if action == "pilot" else 75)
            cmd.add_argument("--edt-plugins-dir", type=Path)
        if action in ("run", "pilot"):
            cmd.add_argument("--platforms", nargs="+", required=True, metavar="BUILD:XML")
        if action in ("plan", "run"):
            cmd.add_argument("--scene", choices=scene_module().SCENES,
                             help="all is for planning only. Run each scene separately.")
    cmd = commands.add_parser("merge-scenes")
    cmd.add_argument("--in", dest="folders", type=Path, nargs="+", required=True)
    cmd.add_argument("--out", type=Path, required=True)
    args = parser.parse_args(argv)
    if args.action == "run" and args.scene == "all":
        parser.error(SEPARATE_SCENES)
    if args.action == "merge-scenes":
        merge_scenes(args.folders, args.out)
        return 0
    if args.action == "pilot" and len(args.platforms) != 1:
        parser.error("pilot requires exactly one build")
    if (getattr(args, "min_free_gb", 0) < 0 or getattr(args, "timeout", 1) < 1
            or getattr(args, "batch_size", 1) < 1 or getattr(args, "max_calls", 1) < 1):
        parser.error("invalid size, space or timeout")
    if args.action == "events" and not (args.plan_only or args.ibcmd_root):
        parser.error("events requires --ibcmd-root or --plan-only")
    plan = inventory() if args.action not in ("build", "events") else None
    if getattr(args, "scene", None):
        plan = scene_module().plan(plan, args.scene)
    if args.action == "plan":
        enums = domains(args.edt_plugins_dir)
        if args.scene:
            enums = scene_module().declare_domains(enums, args.scene)
            all_cases = scene_module().cases(plan, "2.20", enums, args.scene)
        else:
            all_cases = generate(plan, "2.20", enums)
        cases = [c for c in all_cases if c.host not in CHECK_HOSTS]
        calls, fallback = call_estimate(cases, args.batch_size)
        print(json.dumps(dict(groups=Counter(r["group"] for r in plan.values()),
                              accounts=Counter(r["account"] for r in plan.values()),
                              probes=len(cases), hostChecks=sorted(CHECK_HOSTS),
                              conditionalProbes=len(all_cases) - len(cases),
                              callsWithoutRetriesPerBuild=calls + 3,
                              extraCallsIfAllFallbacks=fallback, pilotProbes=len(pilot_cases(cases)),
                              enumSources=enums.sources, literalSources=enums.extra, features=plan), indent=2))
        return 0
    if args.action == "build":
        args.work, *additional = args.work
        if additional and not args.out:
            parser.error("multiple work directories require --out")
    args.work = args.work.absolute()
    prepare(args.work, getattr(args, "min_free_gb", 0), create=args.action in ("run", "pilot"))
    if args.action == "pilot":
        return pilot(args, manifest(args), plan)
    if args.action == "run":
        run(args, manifest(args), plan)
    else:
        meta = read(args.work / "manifest.json")
        if meta.get("scene") and args.action in ("events", "verify"):
            raise ValueError("a scene collection supports run, plan and build only")
        if args.action == "events":
            extend_events(args, meta)
            return 0
        if args.action == "verify":
            return verify(args, meta, plan)
        build(args.work, meta, args.out or args.work, additional)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
