"""Audit saved owner properties and the edit/omission evidence available for each."""
import argparse
from collections import Counter, defaultdict
import csv
from hashlib import sha256
import json
from pathlib import Path
import shutil
import subprocess
import tempfile
import xml.etree.ElementTree as ET

import property_pilot as pilot

MD = "{http://v8.1c.ru/8.3/MDClasses}"
CONTROL_LINK = "e8f9acadd3e3525812bcaa44693cd25e71905404"
METAREAD = "41b15a08282eb5bce00e735882f25d35279e2ebe"
HISTORY = dict(classes=26, fields=146, exact=69, cond=45, name=25, type=7,
               matched=13357, outside_dictionary=10, source_rows="reconstructed")
PILOT = {("CommonModule" if name == pilot.CLIENT else "Catalog", name)
         for name, *_ in pilot.transitions()}


def index_inventory(rows):
    index = {}
    seen = set()
    for row in rows:
        key = row["owner"], row["field"]
        row["context"] = "wrapper.commands" if row["field_id"] == "-" else "owner"
        identity = row["owner"], row["field_id"], row["context"]
        if key in index or identity in seen:
            raise ValueError(f"duplicate control {key}")
        index[key] = row
        seen.add(identity)
    return index


def inventory():
    with Path(__file__).with_name("property_controls.tsv").open(encoding="utf-8") as data:
        rows = index_inventory(csv.DictReader(data, delimiter="\t"))
    groups = Counter(r["metaread"] for r in rows.values())
    if (len({k for k, _ in rows}) != 28 or not PILOT.issubset(rows)
            or groups != dict(exact=75, cond=52, name=29, type=7)):
        raise ValueError("coverage inventory drift")
    return rows


TASK = ("BusinessProcess", "Task")
ADDRESSED = "BusinessProcesses/CovAddressedProcess.xml"
EXTRA_CLASSES = {"ExchangePlan", "InformationRegister"}
HISTORICAL_READS = {"8.3.27.2214": 4243, "8.5.1.1150": 4291, "8.5.1.1529": 4833}


def historical_inventory(expanded):
    rows = {key: row.copy() for key, row in expanded.items() if key[0] not in EXTRA_CLASSES}
    rows[TASK] = dict(owner="BusinessProcess", folder="BusinessProcesses", field="Task",
                      field_id="BusinessProcess.Task", context="owner", metaread="exact",
                      line="55179", conditions="-")
    help_field = rows["Subsystem", "IncludeHelpInContents"]
    help_field["line"] = "57925|" + help_field["line"]
    help_field["conditions"] = "57907|" + help_field["conditions"]
    # Reproduce historical_controls.tsv at 672790045fc9d75981a064cfb0fa627f616a3dab.
    # Group totals alone cannot detect a substitution within a class.
    columns = ("owner", "field", "field_id", "metaread", "line", "conditions")
    lines = ["\t".join(columns)]
    lines.extend("\t".join(rows[key][col] for col in columns) for key in sorted(rows))
    digest = sha256(("\n".join(lines) + "\n").encode()).hexdigest()
    if digest != "2d6ccdc5299efb7f470d5f37140fc8bc6247b6d57cdefb66eb7321e414dc19ce":
        raise ValueError("historical control keys or annotations changed")
    groups = Counter(row["metaread"] for row in rows.values())
    if (len({owner for owner, _ in rows}) != HISTORY["classes"] or not PILOT.issubset(rows)
            or groups != {k: HISTORY[k] for k in ("exact", "cond", "name", "type")}):
        raise ValueError("historical inventory drift")
    return index_inventory(rows.values())


def check_fields(expected, actual):
    difference = expected.keys() ^ actual.keys()
    if difference:
        raise ValueError(f"control field drift: {sorted(difference)}")


def check_zeros(build, fields):
    for name, other in [("CodeLength", "Description"), ("DescriptionLength", "Code")]:
        expected = {f"Catalogs/Cov{name}_0__InputByString{other}.xml"}
        if build != "8.5.1.1150":
            suffix = "Code" if name == "CodeLength" else "Desc"
            expected.add(f"Catalogs/CovErpParityZero{suffix}.xml")
        actual = {p for p, r in fields["Catalog", name].items() if r["value"] == "0"}
        if expected != actual:
            raise ValueError(f"{build} {name} explicit zero drift: {expected ^ actual}")


def metadata_name(element, path):
    if not element.tag.startswith(MD):
        raise ValueError(f"{path.name}: unexpected namespace on {element.tag}")
    return element.tag[len(MD):]


def properties(path, owner=None):
    root = ET.parse(path).getroot()
    if root.tag != MD + "MetaDataObject":
        raise ValueError(f"unexpected metadata root in {path.name}")
    obj, = root
    kind = metadata_name(obj, path)
    if owner is not None and kind != owner:
        raise ValueError(f"unexpected owner in {path.name}")
    props, = obj.findall("{*}Properties")
    metadata_name(props, path)
    return kind, obj.attrib["uuid"], props


def scalar(props, name, path):
    nodes = props.findall("{*}" + name)
    if len(nodes) > 1 or any(len(node) for node in nodes):
        raise ValueError(f"{path.name}: expected at most one scalar {name}")
    if not nodes:
        return None
    metadata_name(nodes[0], path)
    return nodes[0]


# These otherwise isolated probes live outside direct owner scalar slots.
# Keep the boundary explicit. A new probe must be accounted for on both sides.
OTHER_LAYOUTS = {
    "Catalog": "SearchStringModeOnInputByString",
    "CommonAttribute": "ExtendedEdit FillFromFillingValue MarkNegatives MultiLine PasswordMode",
    "Constant": "ExtendedEdit FillChecking MarkNegatives MultiLine PasswordMode",
    "CommonForm": "FormType IncludeHelpInContents",
    "CommonCommand": "Group IncludeHelpInContents ModifiesData ParameterUseMode Representation",
    "EventSubscription": "Event",
    "HTTPService": "RootURL",
}


def scalars(props, path):
    return {metadata_name(f, path): f.text for f in props
            if not len(f) and f.text and f.tag not in (MD + "Name", MD + "Comment", MD + "Synonym")}


def isolated_fields(native):
    pairs = defaultdict(list)
    for path in sorted(native.glob("*/CovTemplate.xml")):
        owner, _, template = properties(path)
        base = scalars(template, path)
        for probe in sorted(path.parent.glob("Cov*_*.xml")):
            name = probe.stem[3:].split("_", 1)[0]
            if name not in base:
                continue
            _, _, props = properties(probe, owner)
            other = scalars(props, probe)
            if name not in other or probe.stem != f"Cov{name}_{other[name]}":
                continue
            if {n for n in base.keys() | other.keys() if base.get(n) != other.get(n)} == {name}:
                pairs[owner, name].append(probe.relative_to(native).as_posix())
    for owner, names in OTHER_LAYOUTS.items():
        for name in names.split():
            if not pairs.pop((owner, name), None):
                raise ValueError(f"missing excluded probe {owner}.{name}")
    return pairs


def owner_file(path, folders, historical):
    parts = path.split("/")
    if len(parts) < 2 or parts[0] not in folders or not path.endswith(".xml"):
        return False
    if len(parts) == 2:
        return True
    # The historical selection counts top-level owners only.
    # Only subsystems nest owners. Ext/CommandInterface.xml is an asset.
    return not historical and len(parts) % 2 == 0 and set(parts[::2]) == {"Subsystems"}


def controls(build, index):
    root = pilot.combined(build) / "native"
    probes = isolated_fields(root)
    # All three pinned profiles have the same named variants. A field
    # can survive the loss of its first variant but then exercise a different edit.
    expected = Path(__file__).with_name("property_probes.txt").read_text(encoding="utf-8").splitlines()
    actual = sorted(path for paths in probes.values() for path in paths)
    if actual != expected:
        raise ValueError(f"{build}: named probe drift {sorted(set(actual) ^ set(expected))}")
    historical = not any(owner in EXTRA_CLASSES for owner, _ in index)
    if historical:
        probes = {key: paths for key, paths in probes.items() if key[0] not in EXTRA_CLASSES}
        probes[TASK] = [ADDRESSED]
    check_fields(index, probes)
    by_folder = defaultdict(list)
    for (owner, name), row in index.items():
        by_folder[owner, row["folder"]].append(name)
    # The named variants do not cover every owner read by this audit.
    # Enumerate once and compare with the independent combined inventory.
    manifest = json.loads((root.parent / "manifest.json").read_bytes())
    folders = {folder for _, folder in by_folder}
    listed = (f["path"] for variant in manifest["variants"] for f in variant["files"])
    expected_paths = Counter(path for path in listed if owner_file(path, folders, historical))
    paths = {}
    for folder in sorted(folders):
        pattern = "**/*.xml" if folder == "Subsystems" and not historical else "*.xml"
        paths[folder] = sorted(p for p in (root / folder).glob(pattern)
                               if owner_file(p.relative_to(root).as_posix(), folders, historical))
    actual_paths = Counter(p.relative_to(root).as_posix() for files in paths.values() for p in files)
    if actual_paths != expected_paths:
        missing = expected_paths - actual_paths
        extra = actual_paths - expected_paths
        raise ValueError(f"{build}: owner inventory drift: missing {missing}, extra {extra}")
    fields = defaultdict(dict)
    seen = set()
    for (owner, folder), names in by_folder.items():
        for path in paths[folder]:
            _, uid, props = properties(path, owner)
            if uid in seen:
                raise ValueError(f"duplicate owner {uid}")
            seen.add(uid)
            for name in names:
                node = scalar(props, name, path)
                if node is None or not node.text:
                    raise ValueError(f"{owner}.{name} requires an explicit scalar in {path.name}")
                fields[owner, name][path.relative_to(root).as_posix()] = dict(
                    uuid=uid, present=True, value=node.text)
    check_fields(index, fields)
    for key, values in fields.items():
        if variant_paths(key[1], values) != sorted(probes[key]):
            raise ValueError(f"{key}: non-isolated or missing edit candidate")
    if historical:
        # Validate all current owners above. Only the saved read sample is
        # limited to owners present at CONTROL_LINK.
        additions = Path(__file__).with_name("property_owner_additions.txt")
        prefix = build + "/"
        later = {line.removeprefix(prefix) for line in additions.read_text(encoding="utf-8").splitlines()
                 if line.startswith(prefix)}
        if missing := later - actual_paths.keys():
            raise ValueError(f"{build}: missing later owners {sorted(missing)}")
        for values in fields.values():
            for path in later & values.keys():
                del values[path]
        if sum(map(len, fields.values())) != HISTORICAL_READS[build]:
            raise ValueError(f"{build}: historical read count drift")
        bind_tasks(paths["Tasks"], fields[TASK])
    check_zeros(build, fields)
    return fields


def bind_tasks(paths, values):
    targets = {}
    for path in paths:
        _, uid, props = properties(path, "Task")
        name = scalar(props, "Name", path)
        if name is None or name.text != path.stem or name.text in targets:
            raise ValueError(f"invalid or ambiguous task name in {path.name}")
        targets[name.text] = uid
    for path, row in values.items():
        name = "CovAddressedTask" if path == ADDRESSED else "CovTask"
        if row["value"] != "Task." + name or name not in targets:
            raise ValueError(f"{path}: unexpected task reference")
        row["target_uuid"] = targets[name]


def stored(helper, build, base, fields):
    evidence = json.loads((pilot.combined(build) / "manifest.json").read_bytes())["evidence"]
    if evidence["status"] != "platform_proven" or evidence["platform_version"] != build:
        raise ValueError(f"{build}: unproven reference")
    objects, schema = {}, defaultdict(list)
    for (owner, name), values in fields.items():
        objects.update({row["uuid"]: owner for row in values.values()})
        schema[owner].append(name)
    request = dict(version=evidence["source_version"], objects=objects, fields=schema)
    data = subprocess.check_output([helper, base], input=json.dumps(request).encode())
    return json.loads(data)


def observation(path, owner, name):
    _, uid, props = properties(path, owner)
    node = scalar(props, name, path)
    result = dict(uuid=uid, present=node is not None, value=node.text if node is not None else None)
    if (owner, name) == TASK and result["value"] in ("Task.CovTask", "Task.CovAddressedTask"):
        target = path.parent.parent / "Tasks" / (node.text.removeprefix("Task.") + ".xml")
        if target.is_file():
            _, target_id, target_props = properties(target, "Task")
            target_name = scalar(target_props, "Name", target)
            if target_name is not None and target_name.text == target.stem:
                result["target_uuid"] = target_id
    return result


def variant_paths(name, values):
    if name == "Task":
        return [ADDRESSED] if ADDRESSED in values else []
    return sorted(p for p, r in values.items()
                  if p.count("/") == 1 and p.endswith(f"/Cov{name}_{r['value']}.xml"))


def read_rows(work, index, fields, records):
    result = []
    for key, values in fields.items():
        owner, name = key
        control = index[key]
        template = control["folder"] + "/CovTemplate.xml"
        probes = variant_paths(name, values)
        baseline = records[values[template]["uuid"]]
        for probe in probes:
            pair = records[values[probe]["uuid"]]
            changed = {n for n, value in pair["fields"].items() if baseline["fields"][n] != value}
            if changed != {name} or pair["revision"] != baseline["revision"]:
                raise ValueError(f"{probe}: expected one changed owner field in the same revision")
        for path, expected in values.items():
            source = records[expected["uuid"]]
            slot = source["fields"][name]
            if (slot["id"] or "-") != control["field_id"]:
                raise ValueError(f"{key}: changed FieldId")
            exported = work / "src" / path
            observed = observation(exported, owner, name) if exported.is_file() else None
            if key == TASK and source["revision"] != "30":
                raise ValueError(f"{path}: unexpected process revision")
            first = ("stored_slot" if slot["value"] != expected.get("target_uuid", expected["value"]) else
                     "cf_export" if expected != observed else None)
            result.append(dict(owner=owner, field=name, requested_file=path,
                               operation="read", reference=expected, observed=observed,
                               revision=source["revision"], stored=slot["value"],
                               first_difference=first, probe=path in probes,
                               explicit_zero=expected["value"] == "0",
                               result="changed" if first else "exact"))
    return result


def edit_cases(control, values):
    owner, name = control["owner"], control["field"]
    if (owner, name) in PILOT:
        for case in pilot.cases():
            if case.operation == "saved_cf" and not case.unchanged and case.field == name:
                yield case.path, case
        return
    path = control["folder"] + "/CovTemplate.xml"
    old = values[path]["value"]
    variants = [values[p]["value"] for p in variant_paths(name, values) if values[p]["value"] != old]
    if not variants:
        raise ValueError(f"{owner}.{name}: no independent scalar variant")
    for new in (variants[0], None):
        yield path, pilot.Case("saved_cf", name, old, new)


def change_owner(data, name, old, new):
    # A child can declare a property with the same tag. Only touch the owner.
    body, end, rest = data.partition(b"</Properties>")
    if not end:
        raise ValueError("missing owner properties")
    line, = [s for s in body.splitlines(True) if s.strip() == f"<{name}>{old}</{name}>".encode()]
    replacement = b"" if new is None else line.replace(line.strip(), f"<{name}>{new}</{name}>".encode())
    return pilot.replace_once(body, line, replacement) + end + rest


def edit(binary, build, saved, owner, path, case):
    work = saved / "update"
    target = work / "edit" / path
    original = target.read_bytes()
    try:
        data = change_owner(original, case.field, case.old, case.new)
        target.write_bytes(data)
        supplied = observation(target, owner, case.field)
        if (owner, case.field) == TASK and case.new is not None and "target_uuid" not in supplied:
            raise ValueError("missing replacement task")
        if supplied["present"] != (case.new is not None) or supplied["value"] != case.new:
            raise ValueError(f"wrong edit {owner}.{case.field}")
        error = pilot.measure_cf(binary, work, build, case, saved)
        row = dict(owner=owner, field=case.field, requested_file=path, operation=case.operation,
                   old=case.old, new=case.new, input_sha256=sha256(data).hexdigest(),
                   input=supplied,
                   independent="missing operation-specific reference")
        if error:
            return dict(row, result="refused", error=error)
        after = work / "after" / path
        observed = observation(after, owner, case.field) if after.is_file() else None
        same = observed == row["input"]
        return dict(row, observed=observed, result="exact" if same else "changed",
                    first_difference=None if same else "saved_cf_readback")
    finally:
        target.write_bytes(original)
        (work / "out.cf").unlink(missing_ok=True)
        if (work / "after").exists():
            shutil.rmtree(work / "after")


def summarize(fields, cases):
    groups = defaultdict(lambda: defaultdict(Counter))
    seen = set()
    for row in cases:
        key = row["owner"], row["field"]
        op = row["operation"]
        if op == "saved_cf":
            op = "omit" if row["new"] is None else "change"
        identity = key, op, row["requested_file"] if op == "read" else None
        if key not in fields or identity in seen:
            raise ValueError(f"unknown or duplicate measurement {identity}")
        seen.add(identity)
        for group in ("all", "pilot" if key in PILOT else "remaining", key[0]):
            counts = groups[group][op]
            counts["total"] += 1
            counts[row["result"]] += 1
            if row.get("independent"):
                counts["no_reference"] += 1
            elif row["result"] == "exact":
                counts["verified"] += 1
    expected = {(key, path) for key, values in fields.items() for path in values}
    actual = {(key, path) for key, op, path in seen if op == "read"}
    if actual != expected:
        raise ValueError(f"read inventory drift: {sorted(actual ^ expected)}")
    for op in ("omit", "change"):
        if groups["all"][op]["total"] != len(fields):
            raise ValueError(f"{op}: incomplete controls")
    return groups


def profile(binary, helper, build, index, mode):
    fields = controls(build, index)
    with tempfile.TemporaryDirectory() as root:
        saved = Path(root)
        reference = dict(saved_cf_sha256=pilot.export_saved(binary, build, saved))
        records = stored(helper, build, saved / "base.cf", fields)
        rows = read_rows(saved, index, fields, records)
        read_failures = {(r["owner"], r["field"]) for r in rows if r["first_difference"]}
        server_inputs = {r["requested_file"]: r["reference"]["value"] for r in rows
                         if (r["owner"], r["field"]) == ("CommonModule", "Server")
                         and not r["first_difference"]}
        work = saved / "update"
        work.mkdir()
        (saved / "src").rename(work / "edit")
        original = pilot.tree_digest(work / "edit")
        for i, (key, values) in enumerate(fields.items(), 1):
            if i % 20 == 1:
                print(build, i, *key, flush=True)
            cases = list(edit_cases(index[key], values))
            if Counter(c.new is None for path, c in cases) != {False: 1, True: 1}:
                raise ValueError(f"duplicate or missing edit for {key}")
            for path, case in cases:
                wrong_server = (key == ("CommonModule", pilot.CLIENT)
                                and server_inputs.get(path) != case.server)
                blocked = key in read_failures or wrong_server
                if blocked or (mode == "pilot" and key not in PILOT):
                    rows.append(dict(owner=key[0], field=key[1], requested_file=path,
                                     operation=case.operation, old=case.old, new=case.new,
                                     result="unsupported_read" if blocked else "unsupported",
                                     independent="failed read control" if blocked else "no pilot case"))
                else:
                    rows.append(edit(binary, build, saved, key[0], path, case))
        if original != pilot.tree_digest(work / "edit"):
            raise ValueError("input not restored")
    return dict(build=build, independent=reference, totals=summarize(fields, rows), cases=rows)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("helper", type=Path)
    parser.add_argument("report", type=Path)
    parser.add_argument("--sha256", required=True, help="trusted ibcmd-rs digest")
    parser.add_argument("--inventory", choices=["expanded", "historical"], default="expanded")
    parser.add_argument("--mode", choices=["all", "pilot"], default="all")
    args = parser.parse_args()
    if args.report.exists():
        parser.error("choose a new report")
    binary = args.binary.resolve()
    if pilot.digest(binary) != args.sha256:
        parser.error("executable checksum mismatch")
    version = subprocess.check_output([binary, "--telemetry", "--version"], text=True).strip()
    if not version.startswith("ibcmd-rs "):
        parser.error("unexpected tool")
    fixture = pilot.check_identity(pilot.ROOT)
    link = pilot.git(fixture, "rev-parse", "HEAD")
    index = inventory()
    if args.inventory == "historical":
        index = historical_inventory(index)
    reports = [profile(binary, args.helper.resolve(), b, index, args.mode) for b in pilot.BUILDS]
    if pilot.digest(binary) != args.sha256:
        raise ValueError("executable changed during measurement")
    report = dict(version=version, binary_sha256=args.sha256, fixtures=link, mode=args.mode,
                  control_link=CONTROL_LINK, changed_link=link != CONTROL_LINK, metaread=METAREAD,
                  unsupported_layouts=OTHER_LAYOUTS, selection=args.inventory,
                  historical=HISTORY, inventory=list(index.values()), profiles=reports)
    with args.report.open("x", encoding="utf-8") as output:
        json.dump(report, output, sort_keys=True, indent=2)
    print("build group operation exact/total changed refused unsupported unsupported_read no_reference")
    for result in reports:
        for group in ("all", "pilot", "remaining"):
            for op, c in result["totals"][group].items():
                print(result["build"], group, op, f"{c['exact']}/{c['total']}", c["changed"],
                      c["refused"], c["unsupported"], c["unsupported_read"], c["no_reference"])


if __name__ == "__main__":
    main()
