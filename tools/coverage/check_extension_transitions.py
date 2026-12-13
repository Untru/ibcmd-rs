"""Run with the binary from the current cargo test. Work directory owned by Rust."""
from pathlib import Path
import json
import shutil
import subprocess
import sys
import xml.etree.ElementTree as ET

from edt_matrix import BUILDS, REGISTRY, model

RIGHTS = "Roles/Cov_Access/Ext/Rights.xml"
TEMPLATE = "CommonTemplates/Cov_Schema/Ext/Template.xml"
FORM = "CommonForms/Cov_Report/Ext/Form.xml"


def require(ok, message):
    if not ok:
        raise ValueError(message)


def rights(path):
    root = ET.parse(path).getroot()
    result = []
    for obj in root.findall("{*}object"):
        result.append((obj.findtext("{*}name"), obj.findtext("{*}right/{*}name"),
                       obj.findtext("{*}right/{*}value")))
    return sorted(result)


def schema(tree):
    # Resolve QName at the value node, including an inline declaration.
    scope, stack = {}, []
    events = ET.iterparse(tree, events=("start-ns", "end", "end-ns"))
    def expanded(value):
        prefix, _, local = value.rpartition(":")
        require(bool(scope.get(prefix)), f"missing namespace for {value}")
        return f"{{{scope[prefix]}}}{local}"
    for event, node in events:
        if event == "start-ns":
            prefix, uri = node
            stack.append((prefix, scope.get(prefix)))
            scope[prefix] = uri
        elif event == "end-ns":
            prefix, old = stack.pop()
            scope[prefix] = old
        elif event == "end":
            attr = "{http://www.w3.org/2001/XMLSchema-instance}type"
            if attr in node.attrib:
                node.set(attr, expanded(node.get(attr)))
            if node.tag == "{http://v8.1c.ru/8.1/data/core}Type":
                node.text = expanded(node.text)
    types = events.root.findall(".//{http://v8.1c.ru/8.1/data/core}Type")
    require([e.text for e in types] == ["{http://v8.1c.ru/8.1/data/enterprise/current-config}CatalogRef.Cov_Own"],
            "missing qualified DCS reference")
    return normalized(events.root)


def normalized(node, preserve=False):
    space = node.get("{http://www.w3.org/XML/1998/namespace}space")
    if space is not None:
        preserve = space == "preserve"
    # Ignore only XML indentation in element-only content. A leaf can
    # carry a significant string of spaces, and a tail can carry data.
    text = node.text or ""
    layout = (len(node) > 0 and not preserve and not text.strip(" \t\r\n")
              and all(not (child.tail or "").strip(" \t\r\n") for child in node))
    return (node.tag, sorted(node.attrib.items()), "" if layout else text,
            [(normalized(child, preserve), "" if layout else (child.tail or "")) for child in node])


def check(source, output, case):
    files = lambda tree: {p.relative_to(tree).as_posix() for p in tree.rglob("*") if p.is_file()}
    left, right = files(source), files(output)
    require(left == right, f"{case}: file set changed {left ^ right}")
    require(RIGHTS in left and "CommonForms/Cov_Report.xml" in left, f"{case}: missing role or form")
    require((left & {TEMPLATE, FORM}) == ({TEMPLATE, FORM} if case == "report" else set()),
            f"{case}: expected report assets changed")
    count = 46 if case == "report" else 44
    expected = [(f"Document.Probe{i:02}", "Read", "true") for i in range(1, count + 1)]
    for path in sorted(left):
        a, b = source / path, output / path
        if path == RIGHTS:
            require(rights(a) == rights(b) == expected, f"{case}: role members")
            def canonical(file):
                root = ET.parse(file).getroot()
                require(root.tag == "{http://v8.1c.ru/8.2/roles}Rights", "role namespace")
                root[:] = sorted(root, key=lambda e: e.findtext("{*}name", ""))
                return [normalized(child) for child in root]
            require(canonical(a) == canonical(b), f"{case}: role properties")
        elif path == TEMPLATE:
            require(schema(a) == schema(b), f"{case}: DCS type or settings")
        elif path == FORM:
            require(ET.parse(a).find("{*}BaseForm") is not None, "missing inherited form")
            require(normalized(ET.parse(a).getroot()) == normalized(ET.parse(b).getroot()),
                    f"{case}: adopted form")
        else:
            require(a.read_bytes() == b.read_bytes(), f"{case}: bytes changed {path}")


def run(exe, platform, work):
    tools = Path(__file__).resolve().parents[2] / "tests/fixtures/1c-fixtures/tools/coverage"
    sys.path.insert(0, str(tools))
    from extension_transitions import generate, dimension_case
    generate(platform, work)
    rows = [json.loads(line) for line in REGISTRY.read_text(encoding="utf-8").splitlines()]
    index, _ = model(rows, platform, BUILDS[platform])
    _, domain = index["InformationRegister", "Dimension", "Indexing"]
    modes = {"DontIndex": "control", "Index": "indexed", "IndexWithAdditionalOrder": "ordered"}
    require(set(modes) == domain, f"review new Indexing domain {domain}")
    cases = {"before": None, "report": None, "control": ["DontIndex"] * 7}
    revision = 9
    for mode in sorted(domain - {"DontIndex"}):
        for position in range(1, 8):
            key = modes[mode]
            if position != 4:
                key += str(position)
                shutil.copytree(work / "control", work / key)
                dimension_case(platform, work / key, mode, position, f"1.2.0.{revision}")
                revision += 1
            fields = ["DontIndex"] * 7
            fields[position - 1] = mode
            cases[key] = fields
    # A tableless Report and a stored register can enter the same update.
    from extension_transitions import add_member, read, replace, write
    from model_trials import extension_controls
    combined = work / "indexed-report"
    shutil.copytree(work / "indexed", combined)
    report = next(tree for name, tree in extension_controls(platform) if name == "minimal-Report")
    (combined / "Reports").mkdir(exist_ok=True)
    (combined / "Reports/Cov_Summary.xml").write_bytes(
        report["Reports/CovTemplate.xml"].replace(b"CovTemplate", b"Cov_Summary"))
    conf = combined / "Configuration.xml"
    add_member(combined, "<Enum>Cov_Provider</Enum>", "Report", "Cov_Summary")
    write(conf, replace(read(conf), "<Version>1.2.0.7</Version>", f"<Version>1.2.0.{revision}</Version>"))
    cases["indexed-report"] = cases["indexed"]
    identity, versions = set(), set()
    for case, expected in cases.items():
        conf = ET.parse(work / case / "Configuration.xml").getroot()
        identity.add(conf[0].attrib["uuid"])
        version = conf.findtext(".//{*}Version")
        require(version and version not in versions and len(identity) == 1, f"{case}: version or identity")
        versions.add(version)
        if expected:
            reg = ET.parse(work / case / "InformationRegisters/Cov_Delivery.xml")
            actual = [e.text for e in reg.findall(".//{*}Dimension/{*}Properties/{*}Indexing")]
            require(actual == expected and len(reg.findall(".//{*}Resource")) == 9, f"{case}: register shape")
        archive = work / (case + ".cfe")
        output = work / (case + "-export")
        options = ["--base-source", work / "base", "--platform", platform, "--no-prompt"]
        reference = [] if case == "before" else ["--source-cfe", work / "before.cfe"]
        for action, a, b, extra in [("bootstrap", work / case, archive, reference),
                                    ("export", archive, output, [])]:
            result = subprocess.run([exe, "cf", action, a, b, *options, *extra], capture_output=True)
            require(result.returncode == 0, f"{platform}/{case}/{action}: {result.stdout!r} {result.stderr!r}")
        check(work / case, output, case)
        if case == "before":
            verification = subprocess.run(
                [exe, "extension-first-install-check", "--platform-profile", "platform-" + platform,
                 "--source-dir", work / case, "--cfe", archive, "--base-source", work / "base", "--no-prompt"],
                capture_output=True, check=True)
            verified = json.loads(verification.stdout)
            require(verified["read_only"] and verified["strict_source_verified"]
                    and verified["supplied_main_source_context"]
                    and verified["requested_platform_profile"] == "platform-" + platform
                    and verified["xml_source_version"] == BUILDS[platform]
                    and verified["configuration_id"] in identity and verified["version"] == version,
                    f"{platform}: first-install input verification")
        print(platform, case, "XML -> CFE -> XML OK")


if __name__ == "__main__":
    run(sys.argv[1], sys.argv[2], Path(sys.argv[3]))
