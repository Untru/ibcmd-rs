"""The cells of a stored form body (#1622).

Some 8.5 properties are written by the platform's export but dropped by its
import, so no XML probe can reach them: a form that spells the element loses it
on the way in. The scene asks the platform the other way round. It saves a
configuration whose forms each carry one copy of a probe element, patches the
cells of those stored bodies inside the .cf, loads the file once and exports
every form once. The element that answers a patched cell names the property that
cell holds.

One form per body: a patched member is a whole form, so two probes can never
answer for each other. Every probe starts from the value the control body
carries and asks the other values of the record's range; the control is written
through the same patch and an untouched twin of it proves that writing a body
changes nothing. A cell the body does not hold on a build is published as
absent, decided by the length of the record and not by a version.

A record keeps the cell's path, the value it held, the value it was given and
the export's answer: the changed elements, "no change", or a refusal with its
stage. The control's own value is published with what its export shows for it.
"""

from __future__ import annotations

import hashlib
import re
import struct
import tempfile
import uuid
import xml.etree.ElementTree as ET
import zlib
from pathlib import Path

import form_oracle as fo
import form_oracle_rest as rest

SCENE = "cells"

#: The host kind, the XML tag, the cell inside the probe record and the whole
#: range of that cell. The scene asks every value of the range except the one
#: the control body carries.
FEATURES = {
    "AutoCommandBar.appearanceMode": dict(host="AutoCommandBar", tag="AppearanceMode",
                                          cell=("20", 3), values=("0", "1", "2", "3")),
    "FormField.showInCard": dict(host="InputField", tag="ShowInCard",
                                 cell=("", 69), values=("0", "1")),
    "FormField.fixInCard": dict(host="InputField", tag="FixInCard",
                                cell=("", 70), values=("0", "1", "2", "3")),
    "ColumnGroupExtInfo.showInCard": dict(host="ColumnGroup", tag="ShowInCard",
                                          cell=("20", 12), values=("0", "1")),
    "ColumnGroupExtInfo.fixInCard": dict(host="ColumnGroup", tag="FixInCard",
                                         cell=("20", 13), values=("0", "1", "2", "3")),
    "RowActionsPanel.fillStdCommands": dict(host="RowActionsPanel", owner="AutoCommandBar", tag="FillStdCommands",
                                            cell=("20", 1), values=("0", "1", "2")),
    "SelectedItemsActionsPanel.fillStdCommands": dict(
        host="SelectedItemsActionsPanel", owner="AutoCommandBar", tag="FillStdCommands",
        cell=("20", 1), values=("0", "1", "2")),
    "SelectedItemsActionsPanel.horizontalAlign": dict(
        host="SelectedItemsActionsPanel", owner="AutoCommandBar", tag="HorizontalAlign", exportTag="HAlign",
        cell=("20", 2), values=("0", "1", "2")),
    "SelectedItemsActionsPanel.appearanceMode": dict(
        host="SelectedItemsActionsPanel", owner="AutoCommandBar", tag="AppearanceMode",
        cell=("20", 3), values=("0", "1", "2")),
}

#: Features with no cell of their own: the record is the evidence. `index` is
#: the convention's place inside the parent record, without the children that
#: follow the record itself; `kind` and the flag 1 before it identify it.
HOLDERS = {
    "RowActionsPanelHolder.rowActionsPanel": dict(
        host="Table", tag="RowActionsPanel", parent="TableTarget", index=113, kind="11"),
    "SelectedItemsActionsPanelHolder.selectedItemsActionsPanel": dict(
        host="Table", tag="SelectedItemsActionsPanel", parent="TableTarget", index=107,
        kind="10"),
}

PLACES = {
    "AutoCommandBar.appearanceMode": dict(
        place={"AutoCommandBar": ["[20][3]"]},
        note="The bar's record keeps the appearance mode at [20][3]. The form's bar and the "
             "table's bar are measured as two records of the same kind."),
    "FormField.showInCard": dict(
        place={"InputField": ["[69]"]},
        note="The input field's record keeps the card visibility at [69], next to the card "
             "pin at [70]."),
    "FormField.fixInCard": dict(
        place={"InputField": ["[70]"]},
        note="The input field's record keeps the card pin at [70], next to the card "
             "visibility at [69]."),
    "ColumnGroupExtInfo.showInCard": dict(
        place={"ColumnGroup": ["[20][12]"]},
        note="The column group's record keeps the card visibility at [20][12], next to the "
             "card pin at [20][13]."),
    "ColumnGroupExtInfo.fixInCard": dict(
        place={"ColumnGroup": ["[20][13]"]},
        note="The column group's record keeps the card pin at [20][13], next to the card "
             "visibility at [20][12]."),
    "RowActionsPanel.fillStdCommands": dict(
        place={"RowActionsPanel": ["[20][1]"]},
        note="The panel's record in the place of the table's command bar keeps the standard "
             "commands flag at [20][1]."),
    "SelectedItemsActionsPanel.fillStdCommands": dict(
        place={"SelectedItemsActionsPanel": ["[20][1]"]},
        note="The panel's record in the place of the table's command bar keeps the standard "
             "commands flag at [20][1]."),
    "SelectedItemsActionsPanel.horizontalAlign": dict(
        place={"SelectedItemsActionsPanel": ["[20][2]"]},
        note="The panel's record in the place of the table's command bar keeps the alignment "
             "at [20][2]."),
    "SelectedItemsActionsPanel.appearanceMode": dict(
        place={"SelectedItemsActionsPanel": ["[20][3]"]},
        note="The panel's record in the place of the table's command bar keeps the appearance "
             "mode at [20][3]."),
    "RowActionsPanelHolder.rowActionsPanel": dict(
        place={"Table": ["[113]"]},
        note="The table's record holds the row actions panel itself: a record of kind 11 "
             "at [113], after its flag 1 at [112]. No cell is written; the record's place is the "
             "evidence."),
    "SelectedItemsActionsPanelHolder.selectedItemsActionsPanel": dict(
        place={"Table": ["[107]"]},
        note="The table's record holds the selected items actions panel itself: a record of "
             "kind 10 at [107], after its flag 1 at [106]. No cell is written; the record's place is the "
             "evidence."),
}

#: The record the probe element must have, so that its cell is found by name.
PROBE_NAME = "ProbeTarget"


# ---------------------------------------------------------------------------
# Plan
# ---------------------------------------------------------------------------

def declarations(inventory):
    """Replace the rows of the measured features with scene rows."""
    missing = (set(FEATURES) | set(HOLDERS)) - set(inventory)
    if missing:
        raise ValueError("unknown scene feature: " + ", ".join(sorted(missing)))
    rows = {key: dict(inventory[key], account="scene", scene=SCENE, hosts=[row["host"]],
                      xmlTag=row["tag"], shapeEvidence="repository")
            for key, row in {**FEATURES, **HOLDERS}.items()}
    for row in rows.values():
        row.pop("status", None)
        row.pop("reason", None)
    return rows


# ---------------------------------------------------------------------------
# Bodies
# ---------------------------------------------------------------------------

def spans(text):
    """[(path, start, end)] of every node; path is a tuple of indexes."""
    result, stack, indexes, start = [], [], [], None
    position = 0

    def close(end):
        nonlocal start
        if start is not None:
            result.append((tuple(indexes), start, end))
            start = None

    while position < len(text):
        char = text[position]
        if char == '"':
            if start is None:
                start = position
            position += 1
            while True:
                position = text.index('"', position) + 1
                if text[position:position + 1] == '"':
                    position += 1
                else:
                    break
            continue
        if char == "{":
            stack.append((tuple(indexes), position))
            indexes.append(0)
        elif char == ",":
            close(position)
            indexes[-1] += 1
        elif char == "}":
            close(position)
            indexes.pop()
            path, begin = stack.pop()
            result.append((path, begin, position + 1))
        elif not char.isspace() and start is None:
            start = position
        position += 1
    return result


def leaf(node):
    return node.to_compact() if hasattr(node, "to_compact") else str(node)


def node_at(tree, path):
    for index in path:
        tree = tree[index]
    return tree


def record_path(tree, name):
    """A name must identify exactly one record, even before a transplant."""
    def matches(node, path):
        if isinstance(node, list):
            for i, child in enumerate(node):
                if isinstance(child, fo.BraceString) and child.value == name and len(node) > 5:
                    yield path
                yield from matches(child, path + (i,))

    paths = list(matches(tree, ()))
    if len(paths) != 1 or not paths[0]:
        raise ValueError(f"expected one record of {name}, found {len(paths)}")
    return paths[0]


def holds_kind(tree, index, kind):
    """Whether member `index` is a group record of that kind with the flag 1 before it.

    The flag is the owner's own member: 0 stands there when no record follows.
    """
    if not 0 < index < len(tree):
        return False
    flag, child = tree[index - 1], tree[index]
    return (not isinstance(flag, list) and leaf(flag) == "1" and isinstance(child, list)
            and len(child) > 20 and not isinstance(child[5], list) and leaf(child[5]) == kind)


def has_panel(tree, kind):
    """A panel elsewhere contradicts a claim of absence at its declared place."""
    return isinstance(tree, list) and any(
        holds_kind(tree, i, kind) or has_panel(child, kind) for i, child in enumerate(tree))


def path_text(path):
    return "".join(f"[{index}]" for index in path)


def cell_path(tree, group, index):
    """The cell of the probe record, or None when the body does not hold it."""
    found = record_path(tree, PROBE_NAME)
    record = node_at(tree, found)
    if group:
        if len(record) <= int(group):
            return None
        found += (int(group),)
        record = record[int(group)]
        if not isinstance(record, list):
            raise ValueError("malformed group at " + path_text(found))
    if len(record) <= index:
        return None
    if isinstance(record[index], list):
        raise ValueError("expected scalar at " + path_text(found + (index,)))
    return found + (index,)


def edited(body, path, value):
    """The body with the node at `path` replaced by `value`."""
    where = {node: (start, end) for node, start, end in spans(body)}
    if path not in where:
        raise ValueError("no node at " + path_text(path))
    start, end = where[path]
    return body[:start] + value + body[end:]


def transplant(body, kind):
    """The panel's own record in the place of the bar's, with the bar's identity.

    The record keeps its own kind; only the identity of the element that held
    the place (its id and its name) is carried over, so that the export reads
    the record as the command bar of the table.
    """
    tree = fo.parse_brace_ast(body)
    key, = [k for k, row in HOLDERS.items() if row["kind"] == kind]
    parent, reason = panel_parent(tree, key)
    if reason:
        raise ValueError(reason)
    panel = parent + (HOLDERS[key]["index"],)
    bar = record_path(tree, PROBE_NAME)
    if (bar != parent + (60,) or leaf(node_at(tree, bar + (5,))) != "9"
            or leaf(node_at(tree, bar + (6,))) != '"' + PROBE_NAME + '"'):
        raise ValueError("expected the named table command bar at [60]")
    where = {path: (start, end) for path, start, end in spans(body)}
    text = body[where[panel][0]:where[panel][1]]
    for member in (1, 6):
        if bar + (member,) not in where or panel + (member,) not in where:
            raise ValueError("no identity member " + str(member))
        start, end = where[bar + (member,)]
        text = edited(text, (member,), body[start:end])
    return body[:where[bar][0]] + text + body[where[bar][1]:]


def panel_parent(tree, key):
    row = HOLDERS[key]
    parent = record_path(tree, row["parent"])
    table = node_at(tree, parent)
    index, kind = row["index"], row["kind"]
    if holds_kind(table, index, kind):
        return parent, ""
    if has_panel(tree, kind):
        raise ValueError(f"panel of kind {kind} outside {row['parent']}[{index}]")
    if len(table) < index:
        return parent, f"{row['parent']} length {len(table)} has no flag for [{index}]"
    if leaf(table[index - 1]) == "0":
        return parent, f"{row['parent']} flag [{index - 1}] is 0"
    raise ValueError(f"malformed panel at {row['parent']}[{index}]")


def holder_place(body, key):
    parent, reason = panel_parent(fo.parse_brace_ast(body), key)
    return path_text(parent), path_text((HOLDERS[key]["index"],)), reason


def absence(body, key):
    """Recheck the archived record boundary independently of the saved reason."""
    tree = fo.parse_brace_ast(body)
    if key in HOLDERS:
        return panel_parent(tree, key)[1]
    spec = FEATURES[key]
    record = record_path(tree, PROBE_NAME)
    if spec["host"].endswith("Panel"):
        holder, = [k for k, row in HOLDERS.items() if row["tag"] == spec["host"]]
        _, reason = panel_parent(tree, holder)
        if reason:
            return reason
    group, index = spec["cell"]
    if cell_path(tree, group, index) is None:
        node = node_at(tree, record)
        if group and len(node) > int(group):
            node = node[int(group)]
        return f"{PROBE_NAME} length {len(node)} has no cell " + PLACES[key]["place"][spec["host"]][0]
    return ""


def patched_cf(source, target, bodies):
    """A copy of a saved .cf with the named members replaced.

    `bodies` maps a member name to its new text. A stream has to fit the pages
    the old one occupies: the scene reserves room with a long title that every
    written body drops (see `SLACK`), because a packed body of a different size
    would not fit the pages the platform saved.
    """
    buffer = bytearray(Path(source).read_bytes())
    wide = buffer[fo.FORMAT16_BASE_OFFSET + 20:fo.FORMAT16_BASE_OFFSET + 22] == b"\r\n"
    if wide:
        base, first, step, fmt, end, head = (fo.FORMAT16_BASE_OFFSET, 20, 24, "<QQQ",
                                             fo.FORMAT16_SENTINEL, 55)
        chain = lambda offset: fo._read_v8_chain_64(buffer, base, offset)
    else:
        base, first, step, fmt, end, head = 0, 16, 12, "<III", fo.FORMAT15_SENTINEL, 31
        chain = lambda offset: fo._read_v8_chain_32(bytes(buffer), offset)
    left = dict(bodies)
    for position in range(0, len(chain(first)) - step + 1, step):
        header, data, mark = struct.unpack_from(fmt, chain(first), position)
        if mark != end:
            break
        name = chain(header)[20:].decode("utf-16le", "ignore").rstrip("\x00").lower()
        if name not in left:
            continue
        text = left.pop(name)
        stream = zlib.compressobj(9, zlib.DEFLATED, -15, 9)
        packed = stream.compress(b"\xef\xbb\xbf" + text.encode("utf-8")) + stream.flush()
        offset, rest, width = data, packed, 16 if wide else 8
        first_page = True
        while rest:
            page = base + offset
            _, size, following = (int(x, 16) for x in buffer[page:page + head].split())
            if first_page:
                buffer[page + 2:page + 2 + width] = f"{len(packed):0{width}x}".encode()
                first_page = False
            part, rest = rest[:size], rest[size:]
            buffer[page + head:page + head + len(part)] = part
            offset = following
            if rest and following == end:
                raise ValueError("no room for " + name)
    if left:
        raise ValueError("members not found: " + ", ".join(sorted(left)[:3]))
    Path(target).write_bytes(buffer)


# ---------------------------------------------------------------------------
# Forms
# ---------------------------------------------------------------------------

#: A title the forms carry and every written body drops, so that the packed
#: stream of a probe is smaller than the one the platform saved.
SLACK = "".join(hashlib.sha256(str(part).encode()).hexdigest() for part in range(24))

#: The value table behind the field and the group.
DATA = ('<Attribute name="Data" id="51"><Type><v8:Type>v8:ValueTable</v8:Type></Type>'
        '<Columns><Column name="Cell" id="52"><Type><v8:Type>xs:string</v8:Type></Type>'
        '</Column></Columns></Attribute>')

FIELD = ('<InputField name="{name}" id="{ident}"><DataPath>Data.Cell</DataPath>'
         '<ContextMenu name="{name}CM" id="{menu}"/><ExtendedTooltip name="{name}ET" id="{tip}"/>'
         '</InputField>')

PANELS = ('<RowActionsPanel name="ProbeRowActions" id="81"/>'
          '<SelectedItemsActionsPanel name="ProbeSelectedActions" id="82"/>')


def table(child=""):
    """The one table of a probe form, renamed so that the probe name stays unique."""
    block = (rest.TEMPLATES["Table"].replace(PROBE_NAME, "TableTarget")
             .replace('id="1">', 'id="1"><DataPath>Data</DataPath>', 1))
    return block.replace("</Table>", child + "</Table>")


def wrapped(version, child_items):
    """A probe form with the reserve in its title and no bar of its own."""
    form = fo.wrap_form_xml(version, root_props=f"<Title>{rest.localized(SLACK)}</Title>",
                            child_items=child_items, attributes=DATA)
    return form.replace('\t<AutoCommandBar name="FormCommandBar" id="-1"/>\n', "")


def bar_form(version, which):
    """A form whose only command bar of the probed kind is named `ProbeTarget`."""
    if which == "form":
        form = fo.wrap_form_xml(version, root_props=f"<Title>{rest.localized(SLACK)}</Title>",
                                child_items=table(), attributes=DATA)
        return form.replace('<AutoCommandBar name="FormCommandBar" id="-1"/>',
                            f'<AutoCommandBar name="{PROBE_NAME}" id="-1"/>')
    block = table().replace('name="TableTargetCB"', f'name="{PROBE_NAME}"')
    return wrapped(version, block)


def field_form(version):
    field = FIELD.format(name=PROBE_NAME, ident=71, menu=72, tip=73)
    return wrapped(version, table("<ChildItems>" + field + "</ChildItems>"))


def group_form(version):
    group = ('<ColumnGroup name="{0}" id="74"><Group>Horizontal</Group>'
             '<ExtendedTooltip name="{0}ET" id="75"/><ChildItems>'
             .format(PROBE_NAME) + FIELD.format(name="CellField", ident=71, menu=72, tip=73)
             + '</ChildItems></ColumnGroup>')
    return wrapped(version, table("<ChildItems>" + group + "</ChildItems>"))


def panel_form(version):
    """A form whose table holds both panels and whose bar the panel replaces."""
    block = table().replace(f'<AutoCommandBar name="TableTargetCB" id="2"/>',
                            f'<AutoCommandBar name="{PROBE_NAME}" id="2"/>' + PANELS)
    return wrapped(version, block)


# ---------------------------------------------------------------------------
# Units and cases
# ---------------------------------------------------------------------------

def families():
    """The forms of the scene: a builder, the features it carries, its panel kind."""
    return (
        dict(name="bar-form", form=lambda v: bar_form(v, "form"),
             cells=["AutoCommandBar.appearanceMode"]),
        dict(name="bar-table", form=lambda v: bar_form(v, "table"),
             cells=["AutoCommandBar.appearanceMode"]),
        dict(name="field", form=field_form,
             cells=["FormField.showInCard", "FormField.fixInCard"]),
        dict(name="group", form=group_form,
             cells=["ColumnGroupExtInfo.showInCard", "ColumnGroupExtInfo.fixInCard"]),
        dict(name="row", form=panel_form, cells=["RowActionsPanel.fillStdCommands"],
             kind="11", holders=[k for k, row in HOLDERS.items() if row["kind"] == "11"]),
        dict(name="selected", form=panel_form, kind="10",
             cells=["SelectedItemsActionsPanel.fillStdCommands",
                    "SelectedItemsActionsPanel.horizontalAlign",
                    "SelectedItemsActionsPanel.appearanceMode"],
             holders=[k for k, row in HOLDERS.items() if row["kind"] == "10"]),
    )


def form_name(*parts):
    return "Cell" + fo.sha256_text("/".join(parts))[:16]


def uid_of(form):
    return str(uuid.uuid5(uuid.NAMESPACE_URL, "form-oracle/cells/" + form))


def units(plan, version):
    """One form per family and bar kind, with the features its cells carry."""
    return [dict(name=family["name"], kind=family.get("kind"), xml=family["form"](version),
                 cells=[(key, FEATURES[key]["cell"]) for key in family["cells"]],
                 holders=list(family.get("holders", ())), plan=plan,
                 form=form_name(family["name"]))
            for family in families()]


def probes_for(value, key):
    """The values to probe: the whole range except the one the control holds."""
    return [v for v in FEATURES[key]["values"] if v != value]


def entries(unit):
    """[(key, label, flags)] of a unit's cases, in a stable order."""
    out = []
    for key, _ in unit["cells"]:
        out.extend((key, value, {}) for value in FEATURES[key]["values"])
        out.append((key, "control", dict(controlValue=True)))
    out.extend((key, "place", dict(placeOnly=True)) for key in unit["holders"])
    return out


def case_of(unit, key, label, anchor, absent, record="", **flags):
    """One case. The label carries the unit's name: two forms may hold the same
    cell of the same feature, and their rows must not share an archive name."""
    row = FEATURES.get(key) or HOLDERS[key]
    return rest.Case(key, row["host"], unit["plan"][key]["modelType"], row["tag"],
                     unit["name"] + ":" + label, "", unit["xml"], unit["xml"],
                     evidence="repository", cells=True, anchor=anchor, record=record,
                     absent=absent, **flags)


def cases(plan, version):
    """Every case of the scene for one XML version."""
    return [case_of(unit, key, label, "", "", **flags)
            for unit in units(plan, version) for key, label, flags in entries(unit)]


# ---------------------------------------------------------------------------
# Collection
# ---------------------------------------------------------------------------

class Refused(Exception):
    """The platform refused the load or the export of a patched file."""

    def __init__(self, stage, message, code, root=None):
        # Windows ibcmd reports a diagnostic refusal as unsigned -1.
        normal_exit = 0 < code < 2**31 or (code == 0xffffffff and "[ERROR]" in message)
        entries = rest.error_entries(message)
        # An archive of an earlier version keeps the whole diagnostic on one
        # line, where only the first marker is read: the entry is still there.
        if not entries and "[ERROR]" in message:
            entries = [message]
        if (stage not in ("load", "export") or not normal_exit or not entries
                or re.search(r"crash|unexpected termination|timed? ?out", message, re.I)):
            raise rest.NativeError(stage, rest.diagnostic(message, root) or f"exit {code}")
        # The lines of the diagnostic are its entries: joining them would leave
        # one line that reads as informational, and the archive would then
        # unpack the refusal as a native failure.
        super().__init__(rest.diagnostic(message, root, multiline=True))
        self.stage, self.code = stage, code


def patched(bodies, load, untouched=(), fixed=None):
    """Bisect only probes. Each successful file must repeat the same controls and twins."""
    fixed = fixed or {}
    witnesses = set(untouched) | fixed.keys()
    answers = {}

    def visit(batch):
        try:
            exported = load({**fixed, **batch})
        except Refused as exc:
            if not batch:
                raise
            if len(batch) == 1:
                form, = batch
                answers[form] = dict(error=exc)
                return
            keys = sorted(batch)
            half = len(keys) // 2
            for part in (keys[:half], keys[half:]):
                visit({k: batch[k] for k in part})
            return
        for form in sorted(witnesses):
            if not exported.get(form, {}).get("exported_xml"):
                raise ValueError("missing witness export: " + form)
            if answers.setdefault(form, exported[form]) != exported[form]:
                raise ValueError("inconsistent witness export: " + form)
        for form in batch:
            if not exported.get(form, {}).get("exported_xml"):
                raise ValueError("missing probe export: " + form)
            answers[form] = exported[form]

    visit(bodies)
    if fixed and not witnesses <= answers.keys():
        visit({})
    return answers


def check_witness(control):
    """The duplicate agrees, and transplanting a panel changes only the named bar."""
    if control["witness_xml"] != control["exported_xml"]:
        if changes := rest.export_changes(ET.fromstring(control["witness_xml"]),
                                          ET.fromstring(control["exported_xml"])):
            raise ValueError("writing a body changed the witness export at " + changes[0]["path"])
    if "untouched_xml" in control:
        roots = [ET.fromstring(control[key]) for key in ("untouched_xml", "exported_xml")]
        for root in roots:
            bar, = [node for node in root.iter() if node.get("name") == PROBE_NAME]
            if bar.tag.split("}")[-1] != "AutoCommandBar":
                raise ValueError("expected the named command bar")
            bar.text = None
            del bar[:]
        if changes := rest.export_changes(*roots):
            raise ValueError("transplant changed the export outside the bar: " + changes[0]["path"])


def load_with(session, directory, cf):
    """The native half of `patched`: one load and one export of a patched file."""
    def load(bodies):
        name = "p" + uuid.uuid4().hex[:12]
        target, export = directory / (name + ".cf"), directory / name
        patched_cf(cf, target, {uid_of(form) + ".0": text for form, text in bodies.items()})
        stage = "load"
        result = session.invoke(["config", "load"], target)
        if not result.returncode:
            export.mkdir()
            stage = "export"
            result = session.invoke(["config", "export"], export)
        if result.returncode:
            raise Refused(stage, (result.stderr + "\n" + result.stdout).strip(), result.returncode,
                          getattr(session, "root", None))
        return {path.parent.parent.name: dict(exported_xml=path.read_text(encoding="utf-8-sig"))
                for path in sorted(export.glob("CommonForms/*/Ext/Form.xml"))}
    return load


def collect(session, work, units):
    """Yield (case, control, variant, error) for every probe of the scene."""
    directory = Path(tempfile.mkdtemp(dir=work))
    src, cf = directory / "src", directory / "base.cf"
    forms = {}
    for unit in units:
        unit["witness"] = form_name(unit["name"], "witness")
        unit["untouched"] = form_name(unit["name"], "untouched") if unit["kind"] else ""
        probes = [form_name(unit["name"], key, value)
                  for key, _ in unit["cells"] for value in FEATURES[key]["values"]]
        for role in [unit["form"], unit["witness"], unit["untouched"], *probes]:
            if role:
                forms[role] = (uid_of(role), unit["xml"])
    session.reset()
    session._write_config_tree(src, forms)
    result = session.invoke(["create"], "--import", src)
    if not result.returncode:
        result = session.invoke(["config", "save"], cf)
    if result.returncode:
        error = rest.NativeError("create", rest.diagnostic(
            (result.stderr + "\n" + result.stdout).strip() or f"exit {result.returncode}",
            getattr(session, "root", None)))
        for unit in units:
            for key, label, flags in entries(unit):
                yield case_of(unit, key, label, "", "", **flags), None, None, error
        return
    session.initialized = True
    members = {k.lower(): v for k, v in fo.read_cf_members(cf).items()}
    bodies, fixed, untouched = {}, {}, set()
    for unit in units:
        base = fo.decode_cf_text_member(members[uid_of(unit["form"]) + ".0"]).replace(SLACK, "x")
        unit["base"] = base
        record_path(fo.parse_brace_ast(base), PROBE_NAME)
        unit["places"] = {key: holder_place(base, key) for key in unit["holders"]}
        unit["missing"] = any(reason for _, _, reason in unit["places"].values())
        if unit["missing"]:
            continue
        control = transplant(base, unit["kind"]) if unit["kind"] else base
        fixed[unit["form"]] = control
        if unit["kind"]:
            fixed[unit["witness"]] = control
            untouched.add(unit["untouched"])
        else:
            untouched.add(unit["witness"])
        tree = fo.parse_brace_ast(control)
        record = record_path(tree, PROBE_NAME)
        unit["found"] = {}
        for key, cell in unit["cells"]:
            path = cell_path(tree, *cell)
            if path is None:
                continue
            value = leaf(node_at(tree, path))
            if value not in FEATURES[key]["values"]:
                raise ValueError("unexpected control value for " + key)
            unit["found"][key] = (path_text(path[len(record):]), path_text(record), value)
            for probe in probes_for(value, key):
                bodies[form_name(unit["name"], key, probe)] = edited(control, path, probe)
    answers = patched(bodies, load_with(session, directory, cf), untouched, fixed) if fixed else {}
    for unit in units:
        base = dict(raw_body=unit["base"])
        if unit["missing"]:
            for key, label, flags in entries(unit):
                reason = absence(unit["base"], key)
                yield case_of(unit, key, label, "", reason, **flags), base, None, None
            continue
        control = dict(raw_body=fixed[unit["form"]], **answers[unit["form"]],
                       witness_xml=answers[unit["witness"]]["exported_xml"].replace(SLACK, "x"))
        if unit["kind"]:
            control["untouched_xml"] = answers[unit["untouched"]]["exported_xml"].replace(SLACK, "x")
        check_witness(control)
        for key, label, flags in entries(unit):
            if key in unit["places"]:
                record, place, reason = unit["places"][key]
                yield case_of(unit, key, label, place, reason, record, **flags), base, control, None
                continue
            if key not in unit["found"]:
                reason = absence(control["raw_body"], key)
                yield case_of(unit, key, label, "", reason, **flags), control, None, None
                continue
            anchor, record, value = unit["found"][key]
            case = case_of(unit, key, label, anchor, "", record, **flags)
            if label == "control":
                yield case, control, control, None
            elif label != value:
                form = form_name(unit["name"], key, label)
                answer = answers[form]
                if "error" in answer:
                    yield case, control, None, answer["error"]
                else:
                    yield case, control, dict(raw_body=bodies[form], **answer), None


def run(session, directory, plan, info, args):
    """Collect the scene into the archive the builder reads."""
    names, pairs = {}, {}
    work = Path(tempfile.mkdtemp(dir=session.root))
    try:
        for case, control, variant, error in collect(session, work,
                                                     units(plan, info["xmlVersion"])):
            names[case.name] = [case.key, case.host, case.label]
            pairs[case.name] = session.archive.put(
                [session.archive.pair(case, control, variant, error)])
    finally:
        session.remove(work)
    rest.save(directory / "names.json", names)
    rest.save(directory / "index.json",
              dict(noise=session.archive.put({}), hostChecks={}, pairs=pairs))
