"""Process fixture for the form oracle. Write an independent Format 15 container."""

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

#: Root children that are collections, not properties.
ROOT_CHILDREN = {"AutoCommandBar", "ChildItems", "Attributes", "Commands", "Events", "Parameters"}


def dynamic_list_parts(root):
    """The list attribute, its settings block and the table bound to it."""
    attribute = next((x for x in root.iter()
                      if x.tag.split("}")[-1] == "Attribute"
                      and any(t.text == "cfg:DynamicList" for t in x.iter()
                              if t.tag.split("}")[-1] == "Type")), None)
    if attribute is None:
        return None
    settings = next((x for x in attribute if x.tag.split("}")[-1] == "Settings"), None)
    table = next((x for x in root.iter() if x.tag.split("}")[-1] == "Table"
                  and x.get("name") == "ProbeTarget"), None)
    if settings is None or table is None:
        return None
    return attribute, settings, table


def pairs(element, skip=()):
    """One pair per property, so any change of a value reaches the body."""
    out = []
    for child in element:
        name = child.tag.split("}")[-1]
        if name in skip:
            continue
        text = " ".join(ET.tostring(child, encoding="unicode").split())
        out.append('"%s",{"S","%s"}' % (name, text.replace('"', '""')))
    return ",".join(out)


def dynamic_list_record(root, instance):
    """A body whose list settings and table properties follow the form XML."""
    parts = dynamic_list_parts(root)
    if parts is None:
        return None
    attribute, settings, table = parts
    return ('{revision,{bag,"' + root.get("name", "Form") + '",' + instance +
            pairs(root, ROOT_CHILDREN) + '},module,'
            '{attrs,{9,{' + attribute.get("id") + '},0,"ProbeTarget",{' + pairs(settings) + '}}},'
            '{items,{' + table.get("id") + ',"ProbeTarget",{' + pairs(table, TABLE_CHILDREN) + '}}},'
            '{parameters},{commands}}')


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
        (db / "forms").write_text(json.dumps(forms))
    forms = json.loads((db / "forms").read_text())
    members = {}
    for name, (uid, xml) in forms.items():
        root = ET.fromstring(xml)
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
        if body:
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
