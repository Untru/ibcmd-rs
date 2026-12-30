"""Process fixture for the form oracle. Write an independent Format 15 container."""

import base64
import json
import os
from pathlib import Path
import struct
import sys
import time
import uuid
import xml.etree.ElementTree as ET
import zlib


def block(data):
    return f"\r\n{len(data):08x} {len(data):08x} 7fffffff \r\n".encode() + data


def container(members):
    index = bytearray()
    payload = bytearray()
    offset = 16 + 31 + 12 * len(members)
    for name, value in members.items():
        header = block(bytes(20) + (name + "\0").encode("utf-16le"))
        index.extend(struct.pack("<III", offset, offset + len(header), 0x7fffffff))
        compressor = zlib.compressobj(wbits=-15)
        payload.extend(header + block(compressor.compress(value.encode()) + compressor.flush()))
        offset = 16 + 31 + 12 * len(members) + len(payload)
    return bytes(16) + block(index) + payload


def event_record(root):
    node = next((x for x in root.iter() if x.get("name") == "ProbeTarget"
                 and x.tag.split("}")[-1] in ("ChartField", "Table")), None)
    if node is None:
        return None
    events = node.find("{*}Events")
    groups = [[], []]
    if events is not None:
        events[:] = [x for x in reversed(events) if x.get("name") != "OnActivateRow"]
        if not len(events):
            node.remove(events)
        for event in events:
            name = event.get("name")
            groups[name == "OnChange"].append(f'{name},"{event.text}"')

    def encode(entries):
        return "{" + ",".join([str(len(entries)), *entries, "1", "0"]) + "}"

    return ('{revision,{' + node.get("id") + ',"ProbeTarget",{' + encode(groups[0]) +
            '},' + encode(groups[1]) + '}}')


#: Item children of a table: the bag holds the table's own properties only.
TABLE_CHILDREN = {"ChildItems", "ContextMenu", "AutoCommandBar", "ExtendedTooltip",
                  "SearchStringAddition", "ViewStatusAddition", "SearchControlAddition",
                  "Events"}

#: The table's fixed fields, which the platform stores outside the counted bag.
#: The fixture does not reproduce their places: no probe changes one, and the
#: counted bag it models starts at its own member either way.
TABLE_FIXED = {"DataPath", "CommandBarLocation", "RowPictureDataPath"}

#: The settings children the platform keeps in the `ServerState` document.
DOCUMENT_CHILDREN = {"Field", "CalculatedField", "Parameter"}

#: The header bytes the platform writes in front of a stored document.
DOCUMENT_HEADER = b"\x41\xc1"

#: The property number the control body carries for each table property, in
#: ascending order, read off its counted bag: 5 autoRefresh false, 6
#: autoRefreshPeriod 60, 7 period Custom with two empty dates, 8
#: choiceFoldersAndItems Items, 9 restoreCurrentRow false, 10 topLevelParent
#: undefined, 11 showRoot true, 12 allowRootChoice false, 14
#: updateOnDataChange Auto, 20 allowGettingCurrentRowURL true. RowFilter is 13,
#: the number the repository's corpus walk found it at. The bag holds only the
#: properties the form names, so its count and the place of every pair move
#: with the fields in use.
TABLE_BAG_KEYS = (
    ("AutoRefresh", 5),
    ("AutoRefreshPeriod", 6),
    ("Period", 7),
    ("ChoiceFoldersAndItems", 8),
    ("RestoreCurrentRow", 9),
    ("TopLevelParent", 10),
    ("ShowRoot", 11),
    ("AllowRootChoice", 12),
    ("RowFilter", 13),
    ("UpdateOnDataChange", 14),
    ("UserSettingsGroup", 16),
    ("AllowGettingCurrentRowURL", 20),
)

#: The key a form root's counted bag gives the group the form settles into.
GROUP_LIST_KEY = 1

#: Where the platform puts each bag inside the record that carries it. The
#: records are longer than this fixture models, so the slots are reproduced
#: with fixed fields that never move.
ATTRIBUTE_BAG_SLOT = 14
TABLE_BAG_SLOT = 54
FORM_BAG_SLOT = 18

#: The stored period: a standard-period reference, then the variant and the
#: two dates in the platform's `YYYYMMDDHHMMSS` spelling.
STANDARD_PERIOD_UUID = "2fdc88ec-7c9b-43cd-8b0d-7d4dbbd0d1b3"
STANDARD_PERIOD_VARIANTS = {"Custom": "0", "LastMonth": "1"}
CHOICE_FOLDERS_UUID = "59ef2b80-c86b-11d5-a3c1-0050bae0a776"
CHOICE_FOLDERS_CODES = {"Items": "0", "Folders": "1", "FoldersAndItems": "2"}
UPDATE_ON_DATA_CHANGE_UUID = "eac7bfa0-10b4-4369-996c-d258871ad519"


def dynamic_list_parts(root):
    """The list attribute, its settings block and the table bound to it."""
    attribute = next((x for x in root.iter()
                      if x.tag.split("}")[-1] == "Attribute"
                      and any(t.text == "cfg:DynamicList" for t in x.iter()
                              if t.tag.split("}")[-1] == "Type")), None)
    if attribute is None:
        return None
    settings = next((x for x in attribute if x.tag.split("}")[-1] == "Settings"), None)
    name = attribute.get("name")
    table = next((x for x in root.iter() if x.tag.split("}")[-1] == "Table"
                  and (x.findtext("{*}DataPath") or "").strip() == name), None)
    if settings is None or table is None:
        return None
    return attribute, settings, table


def flat(element):
    return " ".join(ET.tostring(element, encoding="unicode").split())


def value_text(element):
    """A portable projection of one property: no markup and no path-like text.

    The real platform stores a typed value here, not the XML it read. The
    projection keeps every name, attribute and text so that any change of the
    element still reaches the body, and it keeps the report free of XML.
    """
    parts = [element.tag.split("}")[-1]]
    parts.extend(f"{name.split('}')[-1]}={value}" for name, value in sorted(element.attrib.items()))
    text = " ".join((element.text or "").split())
    if text:
        parts.append(text)
    parts.extend(value_text(child) for child in element)
    return "(" + " ".join(parts) + ")"


def property_pairs(element, skip=()):
    """One pair per property; a property the form spells twice becomes one pair.

    A stored bag never repeats a name, so a repeated child is folded into the
    value of its single pair instead of producing two pairs of the same name.
    """
    values = {}
    for child in element:
        name = child.tag.split("}")[-1]
        if name in skip:
            continue
        values.setdefault(name, []).append(value_text(child))
    return [(name, '{"S","%s"}' % " ".join(parts).replace('"', '""'))
            for name, parts in values.items()]


def record(members):
    return "{" + ",".join(members) + "}"


def padded(members, slot):
    """Fill a record up to the member the platform puts the bag in."""
    if len(members) > slot:
        raise ValueError("the record is longer than the bag slot")
    fill = []
    while len(fill) < slot - len(members):
        fill.append("{0}" if len(fill) % 2 else "0")
    return [*members, *fill]


def named_bag(pairs):
    """A named bag `{0,<count>,"Name",<value>,…}`: the count at member 1."""
    entries = ["0", str(len(pairs))]
    for name, value in pairs:
        entries.extend([json.dumps(name), value])
    return "{" + ",".join(entries) + "}"


def numbered_bag(pairs):
    """A numbered bag's members: the count, then an integer key and a value."""
    entries = [str(len(pairs))]
    for key, value in pairs:
        entries.extend([str(key), value])
    return entries


def base64_lines(raw):
    encoded = base64.b64encode(raw).decode()
    return "\r\r\n".join(encoded[index:index + 64] for index in range(0, len(encoded), 64))


def document(children):
    """The `ServerState` value: header bytes, then the XML document they frame."""
    blocks = [child for child in children if child.tag.split("}")[-1] in DOCUMENT_CHILDREN]
    body = "".join(flat(child) + "\r\n" for child in blocks)
    xml = ('<?xml version="1.0" encoding="UTF-8"?>\r\n'
           '<UniversalListServerOnlyState xmlns="" '
           'xmlns:xs="http://www.w3.org/2001/XMLSchema" '
           'xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance"'
           + (">\r\n" + body + "</UniversalListServerOnlyState>" if blocks else "/>"))
    raw = DOCUMENT_HEADER + b"\xef\xbb\xbf" + xml.encode("utf-8") + b"  "
    return '{"S","%s"}' % base64_lines(raw)


def settings_pairs(settings):
    """The list's own properties; the document children go into `ServerState`."""
    return [*property_pairs(settings, DOCUMENT_CHILDREN), ("ServerState", document(settings))]


def item_id(root, name):
    """The id of the form item a reference property names."""
    for element in root.iter():
        if element.get("name") == name and element.get("id"):
            return element.get("id")
    raise ValueError("the form declares no item " + name)


def stored_date(text):
    """A date the way the platform writes it: fourteen digits, no separators."""
    digits = "".join(char for char in text if char.isdigit())
    return digits[:14].ljust(14, "0") if digits else "00010101000000"


def table_bag_value(name, element, root):
    """The typed value the platform stores for one table property."""
    text = " ".join((element.text or "").split())
    if name in ("AutoRefresh", "RestoreCurrentRow", "ShowRoot", "AllowRootChoice",
                "AllowGettingCurrentRowURL"):
        return '{"B",%d}' % (1 if text == "true" else 0)
    if name == "AutoRefreshPeriod":
        return '{"N",%s}' % text
    if name == "Period":
        variant = (element.findtext("{*}variant") or "Custom").strip()
        if variant not in STANDARD_PERIOD_VARIANTS:
            raise ValueError("unmeasured period variant " + variant)
        start = element.findtext("{*}startDate")
        end = element.findtext("{*}endDate")
        return ('{"#",%s,{%s,%s,%s}}' % (
            STANDARD_PERIOD_UUID, STANDARD_PERIOD_VARIANTS[variant],
            stored_date(start or ""), stored_date(end or "")))
    if name == "ChoiceFoldersAndItems":
        return '{"#",%s,%s}' % (CHOICE_FOLDERS_UUID, CHOICE_FOLDERS_CODES[text])
    if name in ("TopLevelParent", "RowFilter"):
        nil = element.get("{http://www.w3.org/2001/XMLSchema-instance}nil")
        if nil == "true":
            return '{"U"}'
        # The platform did not resolve the type of a reference value: it kept
        # the text it read as a plain string.
        return '{"S","%s"}' % text.replace('"', '""')
    if name == "UpdateOnDataChange":
        return '{"#",%s,%s}' % (UPDATE_ON_DATA_CHANGE_UUID, "0" if text == "Auto" else "1")
    if name == "UserSettingsGroup":
        return '{"N",%s}' % item_id(root, text)
    return '{"S","%s"}' % value_text(element).replace('"', '""')


def table_bag_pairs(table, root):
    """The table's own properties as the counted bag the platform stores."""
    values = {}
    for child in table:
        name = child.tag.split("}")[-1]
        if name in TABLE_CHILDREN or name in TABLE_FIXED:
            continue
        values.setdefault(name, child)
    pairs = []
    for name, key in TABLE_BAG_KEYS:
        element = values.pop(name, None)
        if element is not None:
            pairs.append((key, table_bag_value(name, element, root)))
    if values:
        raise ValueError("unmeasured table property " + ", ".join(sorted(values)))
    return pairs


def dynamic_list_record(root, instance):
    """A body whose list settings and record properties are property bags.

    The attribute record carries a named bag at member 14, the table record a
    numbered bag at member 54 whose record goes on behind it, and the form
    record a numbered bag at member 18.
    """
    parts = dynamic_list_parts(root)
    if parts is None:
        return None
    attribute, settings, table = parts
    attribute_record = record(
        padded(["9", "{" + attribute.get("id") + "}", "0",
                json.dumps(attribute.get("name"))], ATTRIBUTE_BAG_SLOT)
        + [named_bag(settings_pairs(settings))])
    table_record = record(
        padded(["55", table.get("id"), json.dumps(table.get("name"))], TABLE_BAG_SLOT)
        + numbered_bag(table_bag_pairs(table, root)) + ["{0,1,0}"])
    group = (root.findtext("{*}GroupList") or "").strip()
    form_pairs = [(GROUP_LIST_KEY, '{"N",%s}' % item_id(root, group))] if group else []
    form_record = record(
        padded(["bag", json.dumps(root.get("name", "Form")), instance], FORM_BAG_SLOT)
        + numbered_bag(form_pairs) + ["{0,1,0}"])
    return ('{revision,' + form_record + ',module,{attrs,' + attribute_record + '},'
            '{items,' + table_record + '},{parameters},{commands}}')


def check_extension(src, db, name, forms):
    base = json.loads((db / "forms").read_text())
    config = ET.parse(src / "Configuration.xml").getroot()[0]
    props = config.find("{*}Properties")
    assert props.findtext("{*}Name") == name
    assert props.findtext("{*}ObjectBelonging") == "Adopted"
    assert props.findtext("{*}ConfigurationExtensionPurpose") == "Customization"
    assert props.findtext("{*}KeepMappingToExtendedConfigurationObjectsByIDs") == "true"
    assert {x.text for x in config.findall("{*}ChildObjects/{*}CommonForm")} == forms.keys()
    language = ET.parse(src / "Languages/English.xml").getroot()[0]
    assert language.findtext("{*}Properties/{*}ExtendedConfigurationObject") == (db / "language").read_text()
    for form, (uid, xml) in forms.items():
        meta = ET.parse(src / "CommonForms" / (form + ".xml")).getroot()
        assert meta.get("version") == ET.fromstring(xml).get("version")
        assert meta[0].findtext("{*}InternalInfo/{*}PropertyState/{*}State") == "Extended"
        props = meta[0].find("{*}Properties")
        assert props.findtext("{*}ObjectBelonging") == "Adopted"
        assert props.findtext("{*}ExtendedConfigurationObject") == base[form][0] != uid
        original = ET.fromstring(base[form][1])
        assert original.find("{*}BaseForm") is None
        for path in ("Events/Event", "Commands/Command", "Attributes/Attribute", "ChildItems/InputField"):
            assert original.find("{*}" + path.replace("/", "/{*}")) is not None


def adopted_record(root):
    def binding(node):
        mode = node.get("callType")
        handler = json.dumps(node.text)
        if mode == "After":
            return ['""', "2", "0", handler, "1"]
        return [handler, "1", {"Before": "0", "Override": "2", "ChangeAndValidate": "3"}[mode]]

    event = binding(root.find("{*}Events/{*}Event"))
    first, *extra = root.findall("{*}Commands/{*}Command/{*}Action")
    action = binding(first)
    if extra:
        assert extra[0].get("callType") == "After"
        action[1] = "2"
        action.extend([json.dumps(extra[0].text), "1"])
    width = root.findtext("{*}BaseForm/{*}Width")
    form = record([record(event), root.findtext("{*}Width"), root.findtext("{*}ChildItems/{*}InputField/{*}Width")])
    return record(["4", form, '""', "{0}", "{0}", record([record(action)]),
                   "{0}", "{0}", "1", record(["4", record([width])]), "0"])


def main():
    db = Path(sys.argv[sys.argv.index("--db-path") + 1])
    data = Path(sys.argv[sys.argv.index("--data") + 1])
    destination = Path(sys.argv[-1])
    if not all(path.is_absolute() for path in (db, data, destination)):
        raise SystemExit("relative native path")
    if not Path.cwd().samefile(db.parent.parent):
        raise SystemExit("child cwd differs from work folder")
    for key in ("TEMP", "TMP"):
        if not Path(os.environ[key]).samefile(db.parent):
            raise SystemExit(key + " outside scratch directory")
    action = sys.argv[2] if sys.argv[2] == "create" else sys.argv[3]
    extension = next((x.split("=", 1)[1] for x in sys.argv if x.startswith("--extension=")), None)
    if extension:
        assert action in ("import", "save", "export") and sys.argv[-2] == "--extension=" + extension
        if action == "save":
            assert destination.suffix == ".cfe"
    with (db.parent / "calls").open("a") as log:
        print(action, file=log)
    if action == "create":
        db.mkdir()
        (db / "instance").write_text(str(uuid.uuid4()))
    if (db / "broken").exists():
        raise SystemExit("access denied stale database")
    if action in ("create", "import"):
        forms = {}
        for file in (destination / "CommonForms").glob("*.xml"):
            name = file.stem
            xml = (file.parent / name / "Ext/Form.xml").read_text(encoding="utf-8-sig")
            uid = ET.parse(file).getroot()[0].get("uuid")
            forms[name] = (uid, xml)
        if extension:
            check_extension(destination, db, extension, forms)
        elif action == "create" and "--apply" in sys.argv:
            assert "--import" in sys.argv
            language = ET.parse(destination / "Languages/English.xml").getroot()[0]
            (db / "language").write_text(language.get("uuid"))
        (db / (extension or "forms")).write_text(json.dumps(forms))
    forms = json.loads((db / (extension or "forms")).read_text())
    members = {}
    for name, (uid, xml) in forms.items():
        root = ET.fromstring(xml)
        if extension and action == "import" and os.environ.get("FAKE_REJECT_EXTENSION") and (
                root.find("{*}Events/{*}Event").get("callType") == "ChangeAndValidate"):
            (db / "broken").touch()
            print("[ERROR]", destination / "CommonForms" / name / "Ext/Form.xml",
                  "unknown property\ncontinued detail", file=sys.stderr)
            print("[INFO] final import context")
            return 2
        fault = root.findtext("{*}Fault")
        if action in ("create", "import") and fault in ("reject", "crash", "hang", "mystery"):
            (db / "broken").touch()
            if fault == "reject":
                print(destination / "CommonForms" / name / "Ext/Form.xml",
                      "line 17 unknown property Fault", file=sys.stderr)
                return 2
            if fault == "hang":
                time.sleep(20)
            if fault == "mystery":
                print("unexpected termination")
            os._exit(17)
        if action == fault:
            (db / "broken").touch()
            return 3
        # A scene form keeps its list settings and table properties in the
        # body; every other form keeps the event or the plain attribute record.
        dynamic = dynamic_list_parts(root) is not None
        body = None if dynamic else event_record(root)
        if extension:
            body = adopted_record(root)
        elif body:
            xml = ET.tostring(root, encoding="unicode")
        if action == "export":
            out = destination / "CommonForms" / name / "Ext"
            out.mkdir(parents=True)
            (out / "Form.xml").write_text(xml, encoding="utf-8-sig")
        if action == "save":
            if fault == "corrupt":
                continue
            instance = (db / "instance").read_text()
            value = root.findtext(".//{*}Comment", "blank")
            members[uid + ".0"] = dynamic_list_record(root, instance) or body or (
                '{revision,{bag,"' + name + '",' + instance +
                '},module,{attrs,{rev,{41},0,"ProbeTarget",{nested,"' +
                value + '"}}},{parameters},{commands}}')
    if action == "save":
        destination.write_bytes(container(members))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
