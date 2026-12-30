"""The cells of a stored form body (#1622).

Some 8.5 properties are written by the platform's export but dropped by its
import, so no XML probe can reach them: a form that spells the element loses it
on the way in. The scene asks the platform the other way round. It saves a
configuration to a .cf, patches one cell of a form body inside the .cf, loads
that .cf and exports the form again. The element that answers names the property.

A record keeps the cell's path, its old and new value, and the export's answer:
the changed elements, "no change", or a refusal with its stage. A cell the body
does not hold on a build is published as absent, decided by the length of the
record and not by a version, because the scene itself never compares versions.

The scene measures the three features that need no second platform build. The
panels and the panel holders are not probed yet.
"""

from __future__ import annotations

import struct
import tempfile
import uuid
import zlib
from pathlib import Path

import form_oracle as fo
import form_oracle_rest as rest

SCENE = "cells"

#: The host kind, the XML tag and the shape evidence of every measured feature.
#: `inventory()` keeps these rows as transient until the scene replaces them.
FEATURES = {
    "AutoCommandBar.appearanceMode": (("AutoCommandBar",), "AppearanceMode", "repository"),
    "FormField.fixInCard": (("InputField",), "FixInCard", "repository"),
    "ColumnGroupExtInfo.fixInCard": (("ColumnGroup",), "FixInCard", "repository"),
}

PLACES = {
    "AutoCommandBar.appearanceMode": dict(
        place={"AutoCommandBar": ["[20][3]"]},
        note="The bar's record keeps the appearance mode at [20][3]. 0 is Auto and stores "
             "nothing, 1 stores <AppearanceMode>CommandBar</AppearanceMode> and 2 stores "
             "UsualGroup. The form's bar and the table's bar answer the same way."),
    "FormField.fixInCard": dict(
        place={"InputField": ["[70]"]},
        note="The input field's record keeps the card pin at [70]. 0 stores "
             "<FixInCard>false</FixInCard>, 1 stores true and 2 is unset and stores nothing."),
    "ColumnGroupExtInfo.fixInCard": dict(
        place={"ColumnGroup": ["[20][13]"]},
        note="The column group's record keeps the card pin at [20][13]. 0 stores "
             "<FixInCard>false</FixInCard>, 1 stores true and 2 is unset and stores nothing."),
}

#: The cell the control body carries: the middle value, so that both neighbours
#: are patches of one body and the control's own export shows the third.
CONTROL = {
    "AutoCommandBar.appearanceMode": ("20", 3, "1"),
    "FormField.fixInCard": ("", 70, "1"),
    "ColumnGroupExtInfo.fixInCard": ("20", 13, "1"),
}

#: The probes of each feature: the wire value of the cell and the element the
#: export is expected to answer with. An empty element means it stores nothing.
PROBES = {
    "AutoCommandBar.appearanceMode": (("0", "<AppearanceMode>Auto</AppearanceMode>"),
                                      ("2", "<AppearanceMode>UsualGroup</AppearanceMode>")),
    "FormField.fixInCard": (("0", "<FixInCard>false</FixInCard>"), ("2", "")),
    "ColumnGroupExtInfo.fixInCard": (("0", "<FixInCard>false</FixInCard>"), ("2", "")),
}

#: The form of each feature: a bar probes the form's bar or the table's.
FAMILIES = {
    "AutoCommandBar.appearanceMode": "bar",
    "FormField.fixInCard": "field",
    "ColumnGroupExtInfo.fixInCard": "group",
}

#: The record the probe element must have, so that its cell is found by name.
PROBE_NAME = "ProbeTarget"


# ---------------------------------------------------------------------------
# Plan
# ---------------------------------------------------------------------------

def declarations(inventory):
    """Replace the rows of the measured features with scene rows."""
    missing = set(FEATURES) - set(inventory)
    if missing:
        raise ValueError("unknown scene feature: " + ", ".join(sorted(missing)))
    rows = {}
    for key, (hosts, tag, evidence) in FEATURES.items():
        row = rows[key] = dict(inventory[key], account="scene", scene=SCENE,
                               hosts=list(hosts), xmlTag=tag, shapeEvidence=evidence)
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


def record_path(tree, name, path=()):
    """The path of the record whose direct member is the quoted name."""
    if isinstance(tree, list):
        if len(tree) > 5 and any(not isinstance(x, list) and leaf(x).strip('"') == name
                                 for x in tree):
            return path
        for index, child in enumerate(tree):
            found = record_path(child, name, path + (index,))
            if found is not None:
                return found
    return None


def path_text(path):
    return "".join(f"[{index}]" for index in path)


def cell_path(tree, group, index):
    """The cell of the probe record, or None when the body does not hold it."""
    found = record_path(tree, PROBE_NAME)
    if found is None:
        return None
    if group:
        record = node_at(tree, found)
        if len(record) <= int(group) or not isinstance(record[int(group)], list):
            return None
        if len(record[int(group)]) <= index:
            return None
        return found + (int(group), index)
    if len(node_at(tree, found)) <= index:
        return None
    return found + (index,)


def edited(body, path, value):
    """The body with the node at `path` replaced by `value`."""
    where = {node: (start, end) for node, start, end in spans(body)}
    if path not in where:
        raise ValueError("no node at " + path_text(path))
    start, end = where[path]
    return body[:start] + value + body[end:]


def patched_cf(source, target, bodies):
    """A copy of a saved .cf with the named members replaced.

    `bodies` maps a member name to its new text. A stream has to fit the pages
    the old one occupies: every probe here rewrites one cell in place, so the
    compressed size does not grow.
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

#: The value table behind the field and the group.
DATA = ('<Attribute name="Data" id="51"><Type><v8:Type>v8:ValueTable</v8:Type></Type>'
        '<Columns><Column name="Cell" id="52"><Type><v8:Type>xs:string</v8:Type></Type>'
        '</Column></Columns></Attribute>')

FIELD = ('<InputField name="{name}" id="{ident}"><DataPath>Data.Cell</DataPath>'
         '<ContextMenu name="{name}CM" id="{menu}"/><ExtendedTooltip name="{name}ET" id="{tip}"/>'
         '</InputField>')


def table(child=""):
    """The one table of a probe form, renamed so that the probe name stays unique."""
    block = (rest.TEMPLATES["Table"].replace(PROBE_NAME, "TableTarget")
             .replace('id="1">', 'id="1"><DataPath>Data</DataPath>', 1))
    return block.replace("</Table>", child + "</Table>")


def bar_form(version, which):
    """A form whose only command bar of the probed kind is named `ProbeTarget`."""
    if which == "form":
        form = fo.wrap_form_xml(version, child_items=table(), attributes=DATA)
        return form.replace('<AutoCommandBar name="FormCommandBar" id="-1"/>',
                            f'<AutoCommandBar name="{PROBE_NAME}" id="-1"/>')
    # The table is renamed first, so its additions keep naming it; only the
    # bar takes the probe name, and the form's own bar is dropped.
    block = table().replace('name="TableTargetCB"', f'name="{PROBE_NAME}"')
    form = fo.wrap_form_xml(version, child_items=block, attributes=DATA)
    # One command bar only: `target` refuses a duplicated probe name.
    return form.replace('\t<AutoCommandBar name="FormCommandBar" id="-1"/>\n', "")


def field_form(version):
    field = FIELD.format(name=PROBE_NAME, ident=71, menu=72, tip=73)
    return fo.wrap_form_xml(version, child_items=table("<ChildItems>" + field + "</ChildItems>"),
                            attributes=DATA)


def group_form(version):
    group = ('<ColumnGroup name="{0}" id="74"><Group>Horizontal</Group>'
             '<ExtendedTooltip name="{0}ET" id="75"/><ChildItems>'
             .format(PROBE_NAME) + FIELD.format(name="CellField", ident=71, menu=72, tip=73)
             + '</ChildItems></ColumnGroup>')
    return fo.wrap_form_xml(version, child_items=table("<ChildItems>" + group + "</ChildItems>"),
                            attributes=DATA)


def form_of(family, version, suffix):
    """The form of a family; a bar probes the form's bar or the table's."""
    if family == "bar":
        return bar_form(version, "form" if suffix == "form" else "table")
    return field_form(version) if family == "field" else group_form(version)


# ---------------------------------------------------------------------------
# Units and cases
# ---------------------------------------------------------------------------

def units(plan, version):
    """One form per feature and bar kind: the control plus the probes of its cell."""
    out = []
    for key, (hosts, tag, evidence) in FEATURES.items():
        family = FAMILIES[key]
        for suffix in (("form", "table") if family == "bar" else ("",)):
            group, index, value = CONTROL[key]
            out.append(dict(key=key, host=hosts[0], tag=tag, evidence=evidence,
                            modelType=plan[key]["modelType"],
                            form="Cell" + fo.sha256_text(key + suffix)[:16],
                            xml=form_of(family, version, suffix),
                            cell=(group, index, value),
                            probes=[((suffix + value) if suffix else value, value, expected)
                                    for value, expected in PROBES[key]]))
    return out


def cases(plan, version):
    """Every cell probe of the scene for one XML version."""
    return [case for unit in units(plan, version)
            for case in (case_of(unit, label, expected, "", "") for label, _, expected in unit["probes"])]


def case_of(unit, label, expected, anchor, absent):
    return rest.Case(unit["key"], unit["host"], unit["modelType"], unit["tag"], label, expected,
                     unit["xml"], unit["xml"], evidence=unit["evidence"], cells=True,
                     anchor=anchor, absent=absent)


# ---------------------------------------------------------------------------
# Collection
# ---------------------------------------------------------------------------

def batch(session, directory, source, member, form, items):
    """Load a .cf with the members replaced and export it; bisect a refusal."""
    name = "p" + uuid.uuid4().hex[:12]
    patched = directory / (name + ".cf")
    export = directory / name
    patched_cf(source, patched, {member: text for _, text in items})
    stage = "load"
    result = session.invoke(["config", "load"], patched)
    if not result.returncode:
        export.mkdir()
        stage = "export"
        result = session.invoke(["config", "export"], export)
    if result.returncode:
        message = (result.stderr + "\n" + result.stdout).strip()[-400:]
        if len(items) == 1:
            return {items[0][0]: dict(error=(stage, message))}
        half = len(items) // 2
        return {**batch(session, directory, source, member, form, items[:half]),
                **batch(session, directory, source, member, form, items[half:])}
    xml = export / "CommonForms" / form / "Ext/Form.xml"
    text = xml.read_text(encoding="utf-8-sig")
    return {label: dict(exported_xml=text) for label, _ in items}


def measure_unit(session, work, unit):
    """Yield (case, control, variant, error) for every probe of one form."""
    directory = Path(tempfile.mkdtemp(dir=work))
    src, cf = directory / "src", directory / "base.cf"
    uid = str(uuid.uuid5(uuid.NAMESPACE_URL, "form-oracle/cells/" + unit["key"] + unit["form"]))
    group, index, _ = unit["cell"]
    session.reset()
    session._write_config_tree(src, {unit["form"]: (uid, unit["xml"])})
    result = session.invoke(["create"], "--import", src)
    if not result.returncode:
        result = session.invoke(["config", "save"], cf)
    if result.returncode:
        error = rest.NativeError("create", (result.stderr + "\n" + result.stdout).strip()
                                 or f"exit {result.returncode}")
        for label, _, expected in unit["probes"]:
            yield case_of(unit, label, expected, "", ""), None, None, error
        return
    session.initialized = True
    members = {k.lower(): v for k, v in fo.read_cf_members(cf).items()}
    body = fo.decode_cf_text_member(members[uid + ".0"])
    path = cell_path(fo.parse_brace_ast(body), group, index)
    absent = "" if path is not None else (
        "the record of " + PROBE_NAME + " has no cell "
        + (path_text([int(group)]) if group else "") + f"[{index}] on this build")
    items = [("control", body)]
    cells = {}
    for label, value, _ in unit["probes"]:
        if path is None:
            continue
        cells[label] = edited(body, path, value)
        items.append((label, cells[label]))
    answers = batch(session, directory, cf, uid + ".0", unit["form"], items)
    control = answers["control"]
    for label, _, expected in unit["probes"]:
        case = case_of(unit, label, expected, path_text(path) if path is not None else "", absent)
        if path is None:
            yield case, None, None, None
        elif "error" in answers.get(label, {}):
            stage, message = answers[label]["error"]
            yield case, control, None, rest.NativeError(stage, message)
        else:
            yield case, control, dict(raw_body=cells[label],
                                      exported_xml=answers[label]["exported_xml"]), None


def run(session, directory, plan, info, args):
    """Collect the scene into the archive the builder reads."""
    names, pairs = {}, {}
    work = Path(tempfile.mkdtemp(dir=session.root))
    try:
        for unit in units(plan, info["xmlVersion"]):
            for case, control, variant, error in measure_unit(session, work, unit):
                names[case.name] = [case.key, case.host, case.label]
                pairs[case.name] = session.archive.put(
                    [session.archive.pair(case, control, variant, error)])
    finally:
        session.remove(work)
    rest.save(directory / "names.json", names)
    rest.save(directory / "index.json",
              dict(noise=session.archive.put({}), hostChecks={}, pairs=pairs))
