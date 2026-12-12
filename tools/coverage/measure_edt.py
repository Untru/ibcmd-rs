"""Measure complete lightweight trees. No platform tools, no native proof updates."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from collections import Counter, defaultdict
import gzip
import hashlib
import itertools
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

from edt_matrix import ROOT, BUILDS, REGISTRY, model, observe, properties_in

sys.path.insert(0, str(ROOT / "tests/fixtures/1c-fixtures/tools/coverage"))
from model_trials import (binding_controls, controls, extension_controls, form_controls, read_tree,
                          sheet_variants, splice, typed_controls)


def cases(tree, index, edition):
    found, scalar = set(), {}
    for path, data in sorted(tree.items()):
        if not path.endswith(".xml"):
            continue
        root = ET.fromstring(data)
        found.update(observe(root, index, edition))
        order = {node: i for i, node in enumerate(root.iter())}
        for key, domain, node in properties_in(root, index, edition):
            if not len(node) and node.text in domain:
                scalar.setdefault(key, (path, order[node], node.text, sorted(domain)))
    return found, scalar


def compare(expected, actual):
    extra_info = "ConfigDumpInfo.xml" not in expected and "ConfigDumpInfo.xml" in actual
    paths = set(expected) | set(actual)
    if extra_info:
        paths.remove("ConfigDumpInfo.xml")
    different = sorted(p for p in paths if expected.get(p) != actual.get(p))
    return dict(status="different" if different else "exact", paths=different,
                files=len(paths), generated_dump_info=extra_info)


def execute(args, build, route, tree):
    before = shutil.disk_usage(args.temp).free
    if before < 5 * 1024**3:
        raise RuntimeError("reserve below 5 GiB")
    with tempfile.TemporaryDirectory(prefix="edt-", dir=args.temp) as scratch:
        work = Path(scratch)
        source, out = work / "src", work / "out"
        for path, data in tree.items():
            dest = source / path
            if not dest.resolve().is_relative_to(source.resolve()):
                raise ValueError("unsafe relative input")
            dest.parent.mkdir(parents=True, exist_ok=True)
            dest.write_bytes(data)
        if route in ("cf", "cfe"):
            options = ["--platform", build]
            if route == "cfe":
                base = ROOT / "tests/fixtures/1c-fixtures/coverage" / build / "extensions/restructuring/input/base"
                options.extend(["--base-source", base])
            archive = work / ("test." + route)
            commands = [("cf", "bootstrap", source, archive, *options),
                        ("cf", "export", archive, out, *options)]
        else:
            db = work / "db"
            db.mkdir()
            seed = ROOT / "tests/fixtures/file-infobase/empty.1CD.gz"
            (db/"1Cv8.1CD").write_bytes(gzip.decompress(seed.read_bytes()))
            commands = [("infobase", "config", op, "--db-path=" + str(db), path)
                        for op, path in [("import", source), ("export", out)]]
        for command in commands:
            process = subprocess.run([args.exe, *command, "--no-prompt"], capture_output=True,
                                     env=dict(os.environ, TEMP=scratch, TMP=scratch, TMPDIR=scratch),
                                     timeout=120)
            if process.returncode:
                text = (process.stdout + process.stderr).decode(errors="replace")
                detail = text.replace(scratch, "<work>").replace(scratch.replace("\\", "\\\\"), "<work>")
                outcome = dict(status="refused", operation=command[1] if route != "file" else command[2],
                               detail=detail[-560:], code=process.returncode)
                break
        else:
            outcome = compare(tree, read_tree(out))
        size = sum(f.stat().st_size for f in work.rglob("*") if f.is_file())
    if work.exists():
        raise RuntimeError(f"scratch survived: {work}")
    return {**outcome, "cleanup": [scratch, size, before, shutil.disk_usage(args.temp).free, "removed"]}


def mutations(seeds, results, index, edition, pairs, fields_filter=None):
    """Try each available non-default scalar in the smallest passing control."""
    choices, combinations = {}, {}
    for name, tree in sorted(seeds.items(), key=lambda item: (sum(map(len, item[1].values())), item[0])):
        if not eligible(name, results):
            continue
        _, fields = cases(tree, index, edition)
        by_path = defaultdict(list)
        for key, (path, position, old, values) in fields.items():
            if fields_filter and key not in fields_filter:
                continue
            for new in values:
                if old == new:
                    continue
                change = (key + "=" + new, position, new)
                choices.setdefault(change[0], (name, path, [change]))
                by_path[path].append(change)
        if pairs:
            for path, changes in by_path.items():
                for a, b in itertools.combinations(changes, 2):
                    if a[1] == b[1]:
                        continue
                    combinations.setdefault(tuple(sorted([a[0], b[0]])), (name, path, [a, b]))
    for name, path, changes in itertools.chain(choices.values(), combinations.values()):
        source = seeds[name]
        changed = splice(source[path], {pos: value for _, pos, value in changes})
        tree = {**source, path: changed}
        expected = sorted(item[0] for item in changes)
        if not set(expected) <= observe(ET.fromstring(changed), index, edition):
            raise ValueError(f"failed to materialize {expected}")
        yield dict(control=name, path=path, targets=expected), tree


def form_candidates(build, index, rows):
    from model_trials import form_probe
    by_key = {r["key"]: r for r in rows
              if r["record"] == "property" and r["format"] == BUILDS[build]}
    elements = {"Button", "ButtonGroup", "CalendarField", "CheckBoxField", "CommandBar",
                "FormattedDocumentField", "HTMLDocumentField", "InputField", "LabelDecoration",
                "Page", "Pages", "PeriodField", "PictureDecoration", "Popup", "ProgressBarField",
                "Table", "TextDocumentField", "TrackBarField", "UsualGroup"}
    for element in sorted(elements):
        yield "empty-" + element, form_probe(build, element)
    for (owner, element, prop), (key, values) in sorted(index.items()):
        if owner != "Form" or element not in elements or prop in {
                "DataPath", "Type", "CommandName", "ContextMenu", "ExtendedTooltip", "AutoCommandBar"}:
            continue
        # Use only scalar domain tokens. Sample names/expressions are never copied.
        if not values:
            values = {s for s in by_key[key].get("values", {}) if s.isascii() and s.isalpha()
                      and s in {"Left", "Right", "Center", "Top", "Bottom", "Auto", "OnActivate",
                                "Enable", "Disable", "Vertical", "Horizontal", "Compact", "Usual",
                                "Interval", "Multiple", "Single", "None", "Picture", "PictureAndText",
                                "Always", "Broken", "BrokenTilt", "Items", "Folders", "FoldersAndItems",
                                "ShowInDropList", "ShowInDropListAndInInputField", "ShowInInputField"}}
        for value in sorted(values):
            tree = form_probe(build, element, prop, value)
            actual, _ = cases(tree, index, BUILDS[build])
            if key not in actual:
                raise ValueError(f"invalid probe: {key}")
            yield key + "=" + value, tree


def asset_controls(build):
    """Use public test bodies as candidate inputs, never as new platform evidence."""
    seed = ROOT / "tests/fixtures/1c-fixtures/coverage" / build / "corpus-template-bodies/native"
    base = read_tree(seed)
    yield "template-bodies", base
    samples = ROOT / "tests/fixtures"
    for name in ("dcs-area-template", "dcs-link-expressions", "dcs-link-parameter",
                 "dcs-output-parameters", "dcs-parameter-scalar-types", "dcs-query-union-link"):
        path = samples / "native-evidence/8.3.27.2214" / name / "seed/Template.xml"
        yield name, {**base, "CommonTemplates/CovDataCompositionParameters/Ext/Template.xml": path.read_bytes()}
    for name in ("template_fonts", "page_breaks/both", "page_breaks/horizontal"):
        path = samples / "external" / name / "Template.xml"
        yield name, {**base, "CommonTemplates/CovBodyTemplate/Ext/Template.xml": path.read_bytes()}
    # Keep the original cross-version trials above. Independently exercise
    # the settings namespaces of the target edition before compiling.
    dcs = "CommonTemplates/CovDataCompositionParameters/Ext/Template.xml"
    setting = re.compile(rb"<dcsset:settings [^>]+>")
    declaration = setting.search(base[dcs])[0]
    evidence = samples / "native-evidence/8.3.27.2214"
    paths = {"filter": evidence / "dcs-form-list-settings-server-state/seed/Reports/FilterProbeReport/Templates/MainSchema/Ext/Template.xml"}
    for name in ("link-expressions", "link-parameter", "output-parameters", "parameter-scalar-types",
                 "area-template", "query-union-link"):
        paths[name] = evidence / ("dcs-" + name) / "seed/Template.xml"
    for name, path in paths.items():
        raw = path.read_bytes()
        text = setting.sub(declaration, raw)
        if name in {"area-template", "query-union-link"}:
            text = text.replace(b"\r\n", b"\n").replace(b"\n", b"\r\n")
            text = text.replace(b"</template>\t<settingsVariant>", b"</template>\r\n\t<settingsVariant>")
            text = text.removesuffix(b"\r\n")
            text = re.sub(rb"<(query|dcsat:expression)>.*?</\1>",
                          lambda match: match[0].replace(b"&quot;", b'"'), text, flags=re.S)
        if name == "filter" or raw != text:
            yield "dcs-profile-" + name, {**base, dcs: text}
    mxl = "CommonTemplates/CovBodyTemplate/Ext/Template.xml"
    template = (samples / "external/page_breaks/both/Template.xml").read_bytes()
    cells = re.sub(rb"\t<(vertical|horizontal)PageBreak>.*?</\1PageBreak>\r?\n", b"", template, flags=re.S)
    document = re.compile(rb"<document [^>]+>")
    cells = document.sub(document.search(base[mxl])[0], cells, count=1)
    yield "sheet-cells", {**base, mxl: cells}
    picture = [
        ("drawingType", "Picture"), ("id", 1), ("formatIndex", 1),
        ("beginRow", 0), ("beginRowOffset", 0), ("endRow", 0), ("endRowOffset", 100),
        ("beginColumn", 0), ("beginColumnOffset", 0), ("endColumn", 0), ("endColumnOffset", 100),
        ("autoSize", "false"), ("pictureSize", "Proportionally"), ("zOrder", 1), ("pictureIndex", 0),
    ]
    drawing = "\t<drawing>\r\n" + "".join(f"\t\t<{k}>{v}</{k}>\r\n" for k, v in picture) + "\t</drawing>\r\n"
    pictured = base[mxl].replace(b"\t<templateMode>", drawing.encode() + b"\t<templateMode>")
    yield "sheet-picture", {**base, mxl: pictured}
    for name, xml in sheet_variants(base[mxl], cells, pictured):
        yield name, {**base, mxl: xml}
    # Exercise a report-owned schema independently of common templates.
    report = next(tree for name, tree in controls(build) if name == "minimal-Report")
    yield "report-control", report
    owner = "Reports/CovTemplate.xml"
    body = report[owner].replace(b"<ChildObjects/>", b"<ChildObjects>\r\n\t\t\t<Template>MainSchema</Template>\r\n\t\t</ChildObjects>")
    folder = "Reports/CovTemplate/Templates/MainSchema"
    definition = paths["filter"].parents[2] / "MainSchema.xml"
    header = body.split(b"\t<Report ", 1)[0]
    descriptor = header + b"\t<Template " + definition.read_bytes().split(b"\t<Template ", 1)[1]
    schema = setting.sub(declaration, paths["filter"].read_bytes())
    yield "report-schema", {**report, owner: body, folder + ".xml": descriptor,
                            folder + "/Ext/Template.xml": schema}


def resource_controls(build):
    """Small external XML descriptors and their unmodified owners."""
    minimal = {name: tree for name, tree in controls(build)
               if name in {"minimal-CommonPicture", "minimal-StyleItem", "minimal-Catalog", "minimal-Subsystem"}}
    header = ('<?xml version="1.0" encoding="UTF-8"?>\r\n'
              '<{} xmlns="http://v8.1c.ru/8.3/xcf/extrnprops" xmlns:xr="http://v8.1c.ru/8.3/xcf/readable" '
              'xmlns:xs="http://www.w3.org/2001/XMLSchema" xmlns:xsi="http://www.w3.org/2001/XMLSchema-instance" '
              f'version="{BUILDS[build]}">\r\n')
    base = minimal["minimal-CommonPicture"]
    yield "picture-owner", base
    folder = "CommonPictures/CovTemplate/Ext/"
    path = ROOT / "tests/fixtures/1c-fixtures/coverage" / build / "combined/native"
    png = path / "CommonTemplates/CovGraphicalSchemaPng/Ext/Template/Items/Probe/Picture.png"
    for transparent in ("false", "true"):
        picture = (header.format("ExtPicture") + "\t<Picture>\r\n\t\t<xr:Abs>Picture.png</xr:Abs>\r\n"
                   f"\t\t<xr:LoadTransparent>{transparent}</xr:LoadTransparent>\r\n\t</Picture>\r\n</ExtPicture>")
        yield "picture-" + transparent, {**base, folder + "Picture.xml": picture.encode("utf-8-sig"),
                                        folder + "Picture/Picture.png": png.read_bytes()}
    base = minimal["minimal-StyleItem"]
    yield "style-owner", base
    key = "StyleItems/CovTemplate.xml"
    border = base[key].replace(b"<Type>Color</Type>", b"<Type>Border</Type>").replace(
        b'<Value xsi:type="v8ui:Color">#000000</Value>',
        b'<Value xsi:type="v8ui:Border" width="1">\r\n'
        b'\t\t\t\t<v8ui:style xsi:type="v8ui:ControlBorderType">WithoutBorder</v8ui:style>\r\n\t\t\t</Value>')
    yield "style-border", {**base, key: border}
    base = minimal["minimal-Catalog"].copy()
    sub = "Subsystems/CovNavigation"
    base[sub + ".xml"] = minimal["minimal-Subsystem"]["Subsystems/CovTemplate.xml"].replace(
        b"<Name>CovTemplate</Name>", b"<Name>CovNavigation</Name>")
    base["Configuration.xml"] = base["Configuration.xml"].replace(
        b"\t\t\t<Catalog>", b"\t\t\t<Subsystem>CovNavigation</Subsystem>\r\n\t\t\t<Catalog>", 1)
    yield "command-owner", base
    command = '\t\t<Command name="Catalog.CovTemplate.StandardCommand.OpenList">\r\n'
    for visible in ("false", "true"):
        xml = (header.format("CommandInterface") + "\t<CommandsVisibility>\r\n" + command
               + f"\t\t\t<Visibility>\r\n\t\t\t\t<xr:Common>{visible}</xr:Common>\r\n\t\t\t</Visibility>\r\n"
               "\t\t</Command>\r\n\t</CommandsVisibility>\r\n\t<CommandsPlacement>\r\n" + command
               + "\t\t\t<CommandGroup>NavigationPanelImportant</CommandGroup>\r\n\t\t\t<Placement>Auto</Placement>\r\n"
               "\t\t</Command>\r\n\t</CommandsPlacement>\r\n\t<GroupsOrder>\r\n"
               "\t\t<Group>NavigationPanelImportant</Group>\r\n\t</GroupsOrder>\r\n</CommandInterface>")
        yield "command-" + visible, {**base, sub + "/Ext/CommandInterface.xml": xml.encode("utf-8-sig")}
    yield from binding_controls(build)


def prerequisite(name):
    if name.startswith("binding-"):
        return name.replace("binding-", "attribute-", 1)
    if name.startswith("marking-"):
        return "track-owner"
    if name.startswith(("command-", "style-", "picture-")) and not name.endswith("-owner"):
        return name.split("-", 1)[0] + "-owner"
    if name == "report-schema":
        return "report-control"
    if name.startswith("Form."):
        return "empty-" + name.split(".")[1]
    if name.startswith(("dcs-", "template_fonts", "page_breaks/", "sheet-")):
        return "template-bodies"
    if name.startswith("typed-"):
        return name[6:].rsplit("-", 1)[0]
    if name.startswith(("localized-", "members-")):
        return "minimal-" + name.split("-", 1)[1]
    return None


def eligible(name, results):
    parent = prerequisite(name)
    return (results[name]["status"] == "exact"
            and (not parent or results.get(parent, {}).get("status") == "exact"))


def typed_with_controls(build):
    parents = set()
    for name, tree in typed_controls(build):
        parents.add(prerequisite(name))
        yield name, tree
    for name, tree in controls(build):
        if name in parents:
            yield name, tree


def measure(args):
    rows = [json.loads(line) for line in REGISTRY.read_text(encoding="utf-8").splitlines()]
    failures = []
    with ThreadPoolExecutor(max_workers=args.workers) as pool, args.report.open("x", encoding="utf8") as report:
        def record(row):
            print(json.dumps(row, ensure_ascii=False), file=report, flush=True)

        record(dict(sha256=hashlib.sha256(args.exe.read_bytes()).hexdigest(), routes=args.routes,
                    group=args.group, controls_only=args.controls_only, only=args.only,
                    fields=args.fields, prefix=args.prefix,
                    registry=hashlib.sha256(REGISTRY.read_bytes()).hexdigest(), pairs=args.pairs))
        for build, edition in BUILDS.items():
            index, inventory = model(rows, build, edition)
            for route in args.routes:
                generator = {
                    "regular": controls, "typed": typed_with_controls, "forms": form_controls,
                    "assets": asset_controls, "resources": resource_controls,
                    "probes": lambda build: form_candidates(build, index, rows)}[args.group]
                if route == "cfe":
                    series = {"regular": 3, "typed": 4, "forms": 5, "assets": 6, "probes": 7, "resources": 8}[args.group]
                    candidates = None if args.group == "regular" else generator(build)
                    seeds = dict(extension_controls(build, candidates, series))
                else:
                    seeds = dict(generator(build))
                available = seeds
                if args.only:
                    seeds = {k: seeds[k] for k in args.only}
                if args.prefix:
                    seeds = {k: v for k, v in seeds.items() if k.startswith(tuple(args.prefix))}
                if not seeds:
                    raise ValueError("selection contains no control")
                selected = seeds.copy()
                for name in selected:
                    if parent := prerequisite(name):
                        seeds[parent] = available[parent]
                def check(item):
                    spec, tree = item
                    return dict(build=build, route=route, **spec, **execute(args, build, route, tree))

                def batches(items):
                    while group := list(itertools.islice(items, args.workers * 3)):
                        yield from pool.map(check, group)

                confirmed, results, counts = set(), {}, Counter()
                for row in batches((dict(control=k), tree) for k, tree in seeds.items()):
                    name = row["control"]
                    results[name] = row
                    counts["control_" + row["status"]] += 1
                for name, row in results.items():
                    if parent := prerequisite(name):
                        row["prerequisite"] = parent
                    row["eligible"] = eligible(name, results)
                    if row["eligible"]:
                        confirmed.update(cases(seeds[name], index, edition)[0])
                    record(row)
                print(build, route, counts, flush=True)
                tested = set()
                if not args.controls_only:
                    for row in batches(mutations(selected, results, index, edition, args.pairs, args.fields)):
                        kind = "single_" if len(row["targets"]) == 1 else "pair_"
                        counts[kind + row["status"]] += 1
                        if row["status"] == "exact":
                            confirmed.update(row["targets"])
                            tested.add(tuple(row["targets"]))
                        record(row)
                record(dict(build=build, route=route, counts=counts, confirmed=sorted(confirmed),
                            missing=sorted(inventory - confirmed)))
                print(build, route, counts, len(confirmed), "/", len(inventory), flush=True)
                if args.strict:
                    if any(not key.endswith("_exact") for key in counts):
                        failures.append(f"{build}/{route}: {counts}")
                    if args.fields:
                        if len(selected) != 1:
                            raise ValueError("strict field selection requires exactly one control")
                        _, fields = cases(next(iter(selected.values())), index, edition)
                        gaps = missing_combinations(fields, args.fields, tested, args.pairs)
                        if gaps:
                            failures.append(f"{build}/{route}: missing {sorted(gaps)[:5]}")
    if failures:
        raise SystemExit("\n".join(failures))


def missing_combinations(fields, selected, tested, pairs):
    """The control and single changes cover every pair involving an original value."""
    required = set()
    for key in selected:
        if key not in fields or len(fields[key][3]) < 2:
            raise ValueError(f"missing scalar domain: {key}")
        _, _, old, values = fields[key]
        required.update((key + "=" + v,) for v in values if v != old)
    if pairs:
        required.update(tuple(sorted([a, b])) for (a,), (b,) in itertools.combinations(sorted(required), 2)
                        if a.split("=")[0] != b.split("=")[0])
    return required - tested


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", required=True, type=Path)
    parser.add_argument("--temp", type=Path, default=Path(tempfile.gettempdir()))
    parser.add_argument("--report", required=True, type=Path)
    parser.add_argument("--workers", type=int, default=2, choices=range(1, 9))
    parser.add_argument("--routes", nargs="+", choices=["cf", "file", "cfe"], default=["cf", "file"])
    parser.add_argument("--only", nargs="+")
    parser.add_argument("--prefix", nargs="+")
    parser.add_argument("--fields", nargs="+")
    parser.add_argument("--controls-only", action="store_true")
    parser.add_argument("--group", choices=["regular", "typed", "forms", "assets", "probes", "resources"], default="regular")
    parser.add_argument("--pairs", action="store_true")
    parser.add_argument("--strict", action="store_true", help="fail on refusals, differences or missing selected pairs")
    args = parser.parse_args()
    args.exe = args.exe.resolve(strict=True)
    args.temp = args.temp.resolve(strict=True)
    if args.exe.name.lower() not in {"ibcmd-rs", "ibcmd-rs.exe"}:
        parser.error("use the ibcmd-rs executable")
    if args.controls_only and (args.fields or args.pairs):
        parser.error("controls only excludes fields and pairs")
    if args.pairs and not args.fields:
        parser.error("select the fields to exercise together")
    measure(args)
