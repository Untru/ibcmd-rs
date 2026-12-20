"""Exercise #1123 probes on an explicit ibcmd-rs executable, without a database."""
import argparse
from collections import Counter
from contextlib import nullcontext
from hashlib import sha256
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from xml.etree import ElementTree as ET

from fixture_paths import fixture_root

sys.path.insert(0, str(fixture_root() / "tools/coverage"))
import report_trials as trials  # noqa: E402

EDT = "convert src out --source-format edt --target-format xml --source-profile edt-2025.2-xml-2.20 --target-profile xml-2.20"
EDT85 = EDT.replace("2.20", "2.21")
BOOT = "cf bootstrap --base-free --platform 8.3.27 src out.cf"
CONTEXT = "cf bootstrap --platform 8.3.27 --base-source base src out.cfe"
EXPORT = "cf export input.cfe out --platform 8.3.27"

# Classify the original refusal separately from an unrelated regression.
# Matching it still returns a failing process status.
ERROR = {
    "1108-80317": "unsupported storage format 80317",
    "1109-80317": "unsupported storage format 80317",
    "1110-alias": "a choice parameter link names Items.Probe.CurrentData.EditorOwner",
    "1110-group": "a choice parameter link names Items.Probe.CurrentData.EditorOwner",
    "1111-formatter": "com.e1c.g5.v8.dt.formatter.bsl.prefs: unknown EDT project control file",
    "1112-search": "[defaultSearchForm",
    "1112-characteristics": "[characteristics/typeField",
    "1112-choice": "[choiceParameters",
    "1116-load": "InformationRegister ProbeSparseHistory has no generated type Record",
    "1117-record-active": "<CheckBoxField> binds to Rows.Active",
    "1117-sheet": "embedded spreadsheet has an unknown element namespace",
    "1117-event": "<HTMLDocumentField> names an event the writer cannot place",
    "1118-fill": "[fillValue",
    "1118-value-field": "missing required leaf <valueField>",
    "1119-duplicate": "ambiguous main-configuration reference UUID",
    "1120-predefined": "invalid adopted Catalog control predefined",
    "1120-owned": "controls without a binding on an owned child",
    "1121-implicit": "EDT adopted CommonModule has no base UUID",
    "1122-from-edt": "a main-configuration reference context is only for extensions",
    "1122-no-purpose": "a main-configuration reference context is only for extensions",
}
for number, field, variant in [("1113", "commandInterface", "interfaces"), ("1114", "logo", "images")]:
    for case in ("Extended", variant):
        ERROR[f"{number}-{case}"] = f"unsupported ConfigurationExtension state for {field}"


# Invalid controls and deliberately shortened fragments must fail for the
# right reason. Refusing a fragment says nothing about the complete project.
INCOMPLETE_FORMS = {
    "1110-input": "<InputField> binds to Rows.RowsNumber",
    "1117-input": "<InputField> binds to Rows.RowsParent",
    "1117-check": "<CheckBoxField> binds to Object.Rows.RowsPosted",
    "1117-active": "<CheckBoxField> binds to RecordSet.RecordSetActive",
    "1117-picture": "<PictureField> binds to Object.Rows.RowsImage",
    "1117-save": "<Save> names Object.Period",
}
REFUSALS = {
    **INCOMPLETE_FORMS,
    "1110-link": "a choice parameter link names Items.Rows.CurrentData.Owner",
    "1118-predefined": "<items> predefined node missing <type>",
    "1121-no-base": "EDT adopted CommonModule has no base UUID",
    "1121-uuid-only": "EDT CommonModule binding is unchecked",
}


def refusal_status(label, code, output, log):
    if code != 2 or os.path.lexists(output):
        return "unexpected"
    try:
        report = json.loads(log)
    except json.JSONDecodeError:
        return "unexpected"
    errors = report.get("errors") if isinstance(report, dict) else None
    if not isinstance(errors, list) or len(errors) != 1 or not isinstance(errors[0], dict):
        return "unexpected"
    error = errors[0]
    message = error.get("message", "")
    if not isinstance(message, str) or report.get("output_published"):
        return "unexpected"
    reason = REFUSALS[label]
    if label in INCOMPLETE_FORMS or label == "1110-link":
        # A single compiler diagnostic can contain multiple failing rows.
        lines = message.splitlines()
        if (error.get("code") != "base_free_compile_failed"
                or len(lines) != 2
                or lines[0] != "1 rows of the tree cannot be compiled without a base:"
                or not lines[1].endswith(": " + reason + ", which the writer cannot place")):
            return "unexpected"
    elif error.get("code") != "conversion.edt-encode-preflight-failed":
        return "unexpected"
    elif label == "1118-predefined":
        # One preflight error lists all blocked kinds alongside supported ones.
        blocked = [line for line in message.splitlines() if "[BLOCKED:" in line]
        if (len(blocked) != 1 or not blocked[0].lstrip().startswith("ChartOfCharacteristicTypes ")
                or "[BLOCKED: read error: CovTemplate: predefined: " + reason not in blocked[0]):
            return "unexpected"
    elif not message.endswith(reason):
        return "unexpected"
    return "rejected-incomplete" if label in INCOMPLETE_FORMS else "rejected-control"


ADOPTION_GUARDS = {}
for runtime in ("8.3.27", "8.5.1"):
    for kind in ("catalog", "document", "report"):
        for partial in ("uuid-only", "checked-only"):
            ADOPTION_GUARDS[f"1121-{kind}-{partial}-{runtime}"] = (
                "adopted descriptor is missing a checked property" if kind == "report"
                else "adopted object is missing its binding control" if partial == "uuid-only"
                else "adopted object is missing extendedConfigurationObject")
        ERROR[f"1121-{kind}-implicit-{runtime}"] = (
            "adopted descriptor is missing a UUID" if kind == "report"
            else "adopted object is missing its binding control")


def tree_files(root):
    return {p.relative_to(root).as_posix(): p.read_bytes()
            for p in root.rglob("*") if p.is_file()}


def run(binary, label, command, source, *, base=None, previous=None, expected_form=None):
    before = shutil.disk_usage(tempfile.gettempdir()).free
    if before < 256 * 1024**2:
        raise RuntimeError("need 256 MiB free for the small probe")
    keep = os.environ.get("IBCMD_TEST_KEEP_FIXTURES") == "1"
    trial = (nullcontext(tempfile.mkdtemp(prefix="report-trial-")) if keep
             else tempfile.TemporaryDirectory(prefix="report-trial-"))
    with trial as tmp:
        root = Path(tmp).resolve()
        if isinstance(source, bytes):
            (root / ("input.cf" if "input.cf" in command.split() else "input.cfe")).write_bytes(source)
            source = {}
        for folder, files in (("src", source), ("base", base or {})):
            for rel, data in files.items():
                dest = root / folder / rel
                if not dest.resolve().is_relative_to(root / folder):
                    raise ValueError(rel)
                dest.parent.mkdir(parents=True, exist_ok=True)
                dest.write_bytes(data)
        if previous:
            (root / "old.cfe").write_bytes(previous)
        env = dict(os.environ, IBCMD_RS_REPORT_ISSUE="0", IBCMD_RS_TELEMETRY="0",
                   PATH="", TMP=tmp, TEMP=tmp, TMPDIR=tmp)
        result = subprocess.run([binary, *command.split()], cwd=root, env=env,
                                capture_output=True, timeout=90)
        log = (result.stdout + result.stderr).decode("utf-8", "replace")
        output = root / ("out" if command in (EDT, EDT85, EXPORT) else command.split()[-1])
        outcome = tree_files(output) if output.is_dir() else (
            output.read_bytes() if output.is_file() else None)
        status = "ok" if outcome and result.returncode == 0 else "unexpected"
        if status == "ok" and expected_form is not None:
            if not isinstance(outcome, dict) or trials.FORM not in outcome:
                status = "unexpected"
            elif bindings(outcome[trials.FORM]) != bindings(expected_form):
                status = "binding-loss"
        if label in REFUSALS:
            status = refusal_status(label, result.returncode, output, log)
        elif result.returncode == 2 and not outcome and ERROR.get(label, "\0") in log:
            status = "reproduced"
        guards = {
            "1118-unknown-type": "unknown EDT type-id",
            "1118-unknown-type-wide": "unknown EDT type-id",
            "1118-fill-nondefault": "non-default fillValue without a Designer equivalent",
            "1110-foreign": "a choice parameter link names Items.Probe.CurrentData.Unrelated",
            "1122-ordinary": "--base-source requires an extension source package",
            "1116-missing-base": "main configuration has no information register with adopted UUID",
        }
        if label in ADOPTION_GUARDS:
            guards[label] = ADOPTION_GUARDS[label]
        if label in guards:
            rejected = result.returncode == 2 and not outcome and guards[label] in log
            status = "rejected-control" if rejected else "unexpected"
        if label == "1118-unknown-type-wide" and result.returncode == 2 and not outcome:
            if "2992 source cell(s)" in log and "unknown EDT type-id" not in log:
                status = "masked-diagnostic"
        if label == "1116-repeat":
            status = "unexpected"
            try:
                errors = json.loads(log).get("errors", [])
            except json.JSONDecodeError:
                errors = []
            if (result.returncode == 2 and not output.exists() and previous
                    and [e["code"] for e in errors] == ["no_changes"]
                    and (root / "old.cfe").read_bytes() == previous):
                status = "unchanged"
                outcome = previous
        size = sum(p.stat().st_size for p in root.rglob("*") if p.is_file())
    if not keep and root.exists():
        raise RuntimeError(f"scratch not removed: {root}")
    row = dict(case=label, status=status, exit=result.returncode, command=command,
               bytes=size, free_before=before, free_after=shutil.disk_usage(root.parent).free)
    row["kept" if keep else "removed"] = str(root)
    if status == "unexpected":
        row["detail"] = log[-700:]
    print(json.dumps(row, ensure_ascii=False), flush=True)
    return status, outcome if status in ("ok", "unchanged") else None


def check_bindings(check, cases, platform, *, repeat=False):
    boot = f"cf bootstrap --base-free --platform {platform} src out.cf"
    export = f"cf export --platform {platform} input.cf out"
    for key, source in cases:
        tree = source
        # The pinned document_field probe puts a DbObjectTabularSection property
        # on a processor section. Correct only the synthetic input, never a re-export.
        length = b"<LineNumberLength>5</LineNumberLength>"
        for path, xml in source.items():
            if Path(path).parent == Path("DataProcessors") and length in xml:
                tree = trials.replace(tree, path, length, b"")
        labels = (key, key + "-repeat") if repeat else (key,)
        for label in labels:
            body = check(label, boot, tree)
            if not body:
                break
            tree = check(label + "-export", export, body, expected_form=source[trials.FORM])
            if not tree:
                break


def check_fresh_forms(check):
    """Rebuild the XML produced by this binary, keeping the original bindings as the oracle."""
    expected = {"1110-number", "1117-parent", "1117-posted", "1117-active-alone",
                "1117-period-save", "1117-picture-distinct", "1117-picture-shared",
                "1117-picture-shadow"}
    for build, platform in (("8.3.27.2214", "8.3.27"), ("8.5.1.1150", "8.5.1")):
        cases = list(trials.fresh_form_cases(build))
        if len(cases) != len(expected) or {label for label, _ in cases} != expected:
            raise RuntimeError(f"incomplete fresh form controls for {platform}")
        check_bindings(check, cases, platform, repeat=True)


def check_form_owners(check, build, platform):
    cases = list(trials.form_owner_cases(build))
    expected = {f"1147-{mode}-{owner}" for mode in ("distinct", "shared", "shared-renamed")
                for owner in ("CovTemplate", "CovExplanation_Cov")}
    if len(cases) != len(expected) or {label for label, _ in cases} != expected:
        raise RuntimeError("incomplete form owner controls")
    cases.extend(trials.form_command_bar_owner_cases(build))
    cases.extend(trials.form_column_owner_cases(build))
    cases.extend(trials.form_composite_owner_cases(build))
    cases.extend(trials.form_linked_owner_cases(build))
    cases.extend(trials.form_uppercase_owner_cases(build))
    for owner in ("CovTemplate", "CovExplanation_Cov"):
        expected.update(f"1172-{mode}-{owner}" for mode in ("distinct", "shared-renamed"))
        expected.update(f"1147-linked-{mode}-{owner}" for mode in ("both", "first", "second"))
        expected.update(f"1147-uppercase-{mode}-{owner}" for mode in ("distinct", "shared-renamed"))
    expected.update({"1147-column-distinct", "1147-column-shared",
                     "1147-composite-with-save", "1147-composite-no-save"})
    if len(cases) != len(expected) or {label for label, _ in cases} != expected:
        raise RuntimeError("incomplete form binding controls")
    check_bindings(check, cases, platform)
    ambiguous = list(trials.form_ambiguous_owner_cases(build))
    if [key for key, _ in ambiguous] != ["1147-ambiguous-with-save", "1147-ambiguous-no-save"]:
        raise RuntimeError("incomplete ambiguous owner controls")
    for key, source in ambiguous:
        body = check(key, f"cf bootstrap --base-free --platform {platform} src out.cf", source)
        if body:
            # The wire carries the common UUID, without a discriminator for the
            # two processor types. Neither member name is safe to substitute.
            physical = source[trials.FORM].replace("Объект.СвойПериод".encode(),
                                                   b"1/0:e7000000-0022-4000-8000-000000000100")
            check(key + "-export", f"cf export --platform {platform} input.cf out", body,
                  expected_form=physical)


def bindings(xml):
    root = ET.fromstring(xml)
    paths = [(node.get("name"), node.findtext("{*}DataPath")) for node in root.iter()
             if node.find("{*}DataPath") is not None]
    saved = [(attr.get("name"), sorted(f.text for f in attr.findall("{*}Save/{*}Field")))
             for attr in root.findall(".//{*}Attributes/{*}Attribute")]
    return paths, saved


def check_forms(check, build, platform):
    references = (("reference-" + label, tree) for label, tree in trials.reference_cases(build))
    check_bindings(check, references, platform)
    check_form_owners(check, build, platform)
    boot = f"cf bootstrap --base-free --platform {platform} src out.cf"
    export = f"cf export --platform {platform} input.cf out"
    for label, source in trials.form_cases(build):
        blob = check(label, boot, source)
        if not blob:
            continue
        if label in ("control-1117-record-line", "1117-record-active"):
            tree = check(label + "-export", export, blob)
            if tree:
                form = ET.fromstring(tree[trials.FORM])
                member = "Active" if label == "1117-record-active" else "LineNumber"
                paths = [node.text for node in form.findall(".//{*}DataPath")]
                if paths != ["Rows", "Rows." + member, "Items.Rows.CurrentData." + member]:
                    raise RuntimeError("register field binding changed")
        if label in ("control-1110-bound-table", "control-1117-bound-tree"):
            tree = check(label + "-export", export, blob)
            if tree:
                form = ET.fromstring(tree[trials.FORM])
                fields = form.findall(".//{*}Table/{*}ChildItems/{*}InputField")
                paths = [(field.get("name"), field.findtext("{*}DataPath")) for field in fields]
                if paths != [("RowsOwner", "Rows.Owner"), ("RowsOwnerItem", "Rows.Item")]:
                    raise RuntimeError("field name replaced a declared column")
        if label in ("control-1110-member", "1110-alias", "1110-group"):
            tree = check(label + "-export", export, blob)
            if tree:
                form = ET.fromstring(tree[trials.FORM])
                links = form.findall(".//{*}ChoiceParameterLinks/{*}Link/{*}DataPath")
                if [link.text for link in links] != ["Items.Probe.CurrentData.Owner"]:
                    raise RuntimeError("choice link did not retain its bound column")
        if label == "1117-sheet":
            tree = check("1117-sheet-export", export, blob)
            if tree:
                form = ET.fromstring(tree[trials.FORM])
                line = form.find(".//{*}Settings/{*}line")
                if (line is None or line.get("width") != "1" or line.get("gap") != "false"
                        or line.findtext("{*}style") != "Solid"
                        or form.findtext(".//{*}Settings/{*}format/{*}border") != "0"):
                    raise RuntimeError("cell border or line style changed")
        if label == "1117-event":
            tree = check("1117-event-export", export, blob)
            if tree:
                form = ET.fromstring(tree[trials.FORM])
                events = form.findall(".//{*}HTMLDocumentField/{*}Events/{*}Event")
                if [(e.get("name"), e.text) for e in events] != [("OnChange", "ProbeChange")]:
                    raise RuntimeError("lost HTML change handler")


def check_edt_bootstrap(check):
    """#1134. Compile the self-contained variants of the conversion probes."""
    cases = dict(trials.bootstrap_cases())
    if len(cases) != 16:
        raise RuntimeError("expected 16 complete EDT projects")
    for platform, command in (("8.3.27", EDT), ("8.5.1", EDT85)):
        for label, project in cases.items():
            key = f"bootstrap-{platform}-{label}"
            pmf = "DT-INF/PROJECT.PMF"
            source = {**project, pmf: project[pmf].replace(b"8.3.27", platform.encode())}
            xml = check(key, command, source)
            if not xml:
                continue
            package = check(key + "-cf", f"cf bootstrap --base-free --platform {platform} src out.cf", xml)
            if not package:
                continue
            back = check(key + "-xml", f"cf export --platform {platform} input.cf out", package)
            if not back:
                continue
            for tree in (xml, back):
                tree.pop("ConfigDumpInfo.xml", None)
            if platform == "8.5.1":
                # Only the extension compatibility mode follows the reader's
                # edition on ordinary CF export (docs/bootstrap-package-intent.md).
                before = b"<ConfigurationExtensionCompatibilityMode>Version8_3_27</ConfigurationExtensionCompatibilityMode>"
                root = xml["Configuration.xml"]
                if root.count(before) != 1:
                    raise RuntimeError(f"{key}: expected the authored extension compatibility")
                xml["Configuration.xml"] = root.replace(before, before.replace(b"Version8_3_27", b"Version8_5_1"))
            changed = sorted(k for k in xml.keys() | back.keys() if xml.get(k) != back.get(k))
            if changed:
                raise RuntimeError(f"{key}: round trip differs in {changed}")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--edt-bootstrap", action="store_true", help="round-trip complete EDT projects through CF on both profiles")
    modes.add_argument("--register-edit", action="store_true", help="edit a form during and after register adoption")
    modes.add_argument("--movements", action="store_true", help="check recorder document movements on both profiles")
    modes.add_argument("--adoption", action="store_true", help="only replay owner bindings on both profiles")
    modes.add_argument("--form-owners", action="store_true", help="check form field ownership on both profiles")
    modes.add_argument("--fresh-forms", action="store_true", help="rebuild freshly exported form XML on both profiles")
    modes.add_argument("--forms-85", action="store_true", help="only replay forms on 8.5.1.1150")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    if binary.name.lower() not in ("ibcmd-rs", "ibcmd-rs.exe"):
        parser.error("supply ibcmd-rs")
    print(json.dumps({"sha256": sha256(binary.read_bytes()).hexdigest()}))
    counts = Counter()

    def check(*args, **kwargs):
        status, output = run(binary, *args, **kwargs)
        counts[status] += 1
        return output

    if args.edt_bootstrap:
        check_edt_bootstrap(check)
    elif args.register_edit:
        check_register_edit(check)
    elif args.movements:
        check_movements(check)
    elif args.adoption:
        check_adoption(check)
    elif args.form_owners:
        check_form_owners(check, "8.3.27.2214", "8.3.27")
        check_form_owners(check, "8.5.1.1150", "8.5.1")
    elif args.fresh_forms:
        check_fresh_forms(check)
    elif args.forms_85:
        check_forms(check, "8.5.1.1150", "8.5.1")
    else:
        check_reports(check)
    print(json.dumps({"summary": counts}))
    return int(any(key not in ("ok", "rejected-control", "rejected-incomplete", "unchanged") for key in counts))


def check_register_edit(check):
    """Reference a sparse register in a form, either during adoption or one update later."""
    key = "CommonForms/Cov_ActivationForm/Ext/Form.xml"
    register = "InformationRegisters/ProbeSparseHistory.xml"
    binding = (b'<Attributes>\r\n\t\t<Attribute name="Rows" id="1">\r\n\t\t\t<Type>\r\n'
               b'\t\t\t\t<v8:Type>cfg:InformationRegisterRecordSet.ProbeSparseHistory</v8:Type>\r\n'
               b'\t\t\t</Type>\r\n\t\t</Attribute>\r\n\t</Attributes>')
    for version, edt in (("8.3.27.2214", EDT), ("8.5.1.1150", EDT85)):
        profile = version.rsplit(".", 1)[0]
        label = "1116-edit-" + profile
        donor = trials.DONOR
        try:
            if version == "8.5.1.1150":
                trials.DONOR = trials.ROOT / version
            base = trials.register_base()
        finally:
            trials.DONOR = donor
        inputs = dict(trials.extension_cases())
        trees = []
        for name in ("control-extension", "1116-sparse"):
            data = inputs[name]
            pmf = "DT-INF/PROJECT.PMF"
            data[pmf] = data[pmf].replace(b"8.3.27", profile.encode())
            if name == "1116-sparse":
                data = trials.replace(data, trials.CONFIG, b"1.0.0.2", b"1.0.0.3")
            tree = check(label + "-" + name, edt, data)
            if not tree:
                break
            tree = trials.replace(tree, "Configuration.xml", b"</Language>",
                                  b"</Language>\r\n\t\t\t<CommonForm>Cov_ActivationForm</CommonForm>")
            for path in ("CommonForms/Cov_ActivationForm.xml", key):
                tree[path] = (trials.ROOT / version / "extensions/restructuring/input/baseline" / path).read_bytes()
            trees.append(tree)
        if len(trees) != 2:
            continue
        start, sparse = trees
        if b"GeneratedType" in sparse[register]:
            raise RuntimeError("expected a sparse register")
        old = check(label + "-start", CONTEXT.replace("8.3.27", profile), start, base=base)
        if not old:
            continue
        load = f"cf load --platform {profile} --base old.cfe --base-source base src out.cfe"
        export = f"cf export --platform {profile} --base-source base input.cfe out"
        bound = trials.replace(sparse, key, b"<Attributes/>", binding)
        check(label + "-together", load, bound, base=base, previous=old)
        added = check(label + "-register", load, sparse, base=base, previous=old)
        if added:
            changed = trials.replace(bound, "Configuration.xml", b"1.0.0.3", b"1.0.0.4")
            updated = check(label + "-form", load, changed, base=base, previous=added)
            if updated:
                before = check(label + "-before", export, added, base=base)
                after = check(label + "-after", export, updated, base=base)
                if before and after and (before[register] != after[register]
                                         or b"GeneratedType" not in after[register]
                                         or after[key] != changed[key]):
                    raise RuntimeError("changed register IDs or lost form binding")


def check_movements(check):
    for build in ("8.3.27.2214", "8.5.1.1150"):
        platform = build.rsplit(".", 1)[0]
        for member in ("LineNumber", "Active"):
            label = f"1117-movement-{platform}-{member}"
            tree = trials.movement_form(build, member)
            blob = check(label, BOOT.replace("8.3.27", platform), tree)
            if blob:
                check(label + "-export", f"cf export --platform {platform} input.cf out",
                      blob, expected_form=tree[trials.FORM])


def verify_implicit_module(tree):
    module = ET.fromstring(tree["CommonModules/ProbeModule.xml"])
    states = [(x.findtext("{*}Property"), x.findtext("{*}State"))
              for x in module.findall(".//{*}PropertyState")]
    if (module.findtext(".//{*}ObjectBelonging") != "Adopted"
            or module.find(".//{*}ExtendedConfigurationObject") is not None
            or module.findtext(".//{*}ReturnValuesReuse") != "DuringSession"
            or states != [("Synonym", "Extended"), ("Module", "Extended")]):
        raise RuntimeError("implicit module adoption changed")


def check_module_adoption(check, runtime, command):
    cases = dict(trials.extension_cases())
    descriptor = "src/CommonModules/ProbeModule/ProbeModule.mdo"
    explicit = cases["control-Module-adopted"]
    uuid_only = trials.replace(explicit, descriptor,
                               b"<extendedConfigurationObject>Checked</extendedConfigurationObject>", b"")
    for label, source in (("control-Module-adopted", explicit), ("1121-no-base", cases["1121-no-base"]),
                          ("1121-uuid-only", uuid_only), ("1121-implicit", cases["1121-implicit"])):
        source = trials.replace(source, "DT-INF/PROJECT.PMF", b"8.3.27", runtime.encode())
        xml = check(label, command, source)
        if not xml:
            continue
        if label == "control-Module-adopted":
            module = ET.fromstring(xml["CommonModules/ProbeModule.xml"])
            binding = ET.fromstring(explicit[descriptor]).attrib["extendedConfigurationObject"]
            if (module.findtext(".//{*}ObjectBelonging") != "Adopted"
                    or module.findtext(".//{*}ExtendedConfigurationObject") != binding):
                raise RuntimeError("explicit module binding changed")
        elif label == "1121-implicit":
            verify_implicit_module(xml)
            blob = check(label + "-cfe", f"cf bootstrap --base-free --platform {runtime} src out.cfe", xml)
            if blob:
                back = check(label + "-export",
                             f"cf export --fail-on-opaque --platform {runtime} input.cfe out", blob)
                if back and back != xml:
                    raise RuntimeError(f"{runtime}: implicit module CFE round trip changed")


def check_adoption(check):
    """Vary the owner binding without changing nested bindings or inventing a base."""
    inputs = dict(trials.implicit_adoption_cases())
    for runtime, command in (("8.3.27", EDT), ("8.5.1", EDT85)):
        check_module_adoption(check, runtime, command)
        for kind in ("Catalog", "Document", "Report"):
            label = "1121-" + kind.lower()
            path = f"{kind}s/Probe{kind}.xml"
            mdo = f"src/{kind}s/Probe{kind}/Probe{kind}.mdo"
            pmf = "DT-INF/PROJECT.PMF"
            project = inputs[label + "-explicit"][pmf].replace(b"8.3.27", runtime.encode())
            pair = []
            for variant in ("explicit", "implicit"):
                key = label + "-" + variant
                tree = inputs[key].copy()
                tree[pmf] = project
                pair.append(check(key + "-" + runtime, command, tree))
            descriptor = inputs[label + "-explicit"][mdo]
            binding = ET.fromstring(descriptor).attrib["extendedConfigurationObject"]
            for partial, remove in (
                ("uuid-only", b"<extendedConfigurationObject>Checked</extendedConfigurationObject>"),
                ("checked-only", f' extendedConfigurationObject="{binding}"'.encode()),
            ):
                broken = {**inputs[label + "-explicit"], pmf: project, mdo: descriptor.replace(remove, b"", 1)}
                check(f"{label}-{partial}-{runtime}", command, broken)
            explicit, implicit = pair
            if not explicit or not implicit:
                continue
            marker = f"<ExtendedConfigurationObject>{binding}</ExtendedConfigurationObject>".encode()
            lines = explicit[path].splitlines(keepends=True)
            expected = b"".join(line for line in lines if line.strip() != marker)
            if explicit[path].count(marker) != 1 or marker in expected:
                raise RuntimeError(f"{label} lost its explicit binding")
            if {**explicit, path: expected} != implicit:
                raise RuntimeError(f"{label} changed more than the owner binding")


def check_external_source(source, back):
    # The generator joins the four Table references without a line break.
    def descriptors(tree, tables):
        return {path: data.replace(b"\r\n", b"\n").replace(
                    b"</Table><Table>", b"</Table>\n\t\t\t<Table>")
                for path, data in tree.items()
                if path.startswith("ExternalDataSources/") and ("/Tables/" in path) == tables}

    for tables, kind in ((False, "ExternalDataSource"), (True, "Table")):
        if descriptors(source, tables) != descriptors(back, tables):
            raise RuntimeError(f"{kind} descriptors changed after bootstrap and export")


def check_chart_types(check):
    project = trials.mixed_chart_case()
    types = [("Product", "CatalogRef.Product"), ("Property", "ChartOfCharacteristicTypesRef.Property"),
             ("Account", "ChartOfAccountsRef.Account")]
    for runtime, command in (("8.3.27", EDT), ("8.5.1", EDT85)):
        source = trials.replace(project, "DT-INF/PROJECT.PMF", b"8.3.27", runtime.encode())
        tree = check("1118-mixed-" + runtime, command, source)
        if not tree:
            continue
        path = "ChartsOfCharacteristicTypes/CovTemplate"
        chart = ET.fromstring(tree[path + ".xml"])
        owner = [x.text for x in chart.findall(".//{*}Properties/{*}Type/{*}Type")]
        root = ET.fromstring(tree[path + "/Ext/Predefined.xml"])
        for name in ("Root", "Group"):
            folder, = root.findall("{*}Item")
            if (folder.findtext("{*}Name") != name or folder.findtext("{*}IsFolder") != "true"
                    or folder.findtext("{*}Type") != ""):
                raise RuntimeError(f"{runtime}: predefined folder {name} changed")
            root = folder.find("{*}ChildItems")
        refs = [(leaf.findtext("{*}Name"), leaf.findtext("{*}IsFolder"),
                 [x.text for x in leaf.findall("{*}Type/{*}Type")]) for leaf in root.findall("{*}Item")]
        expected = [(name, "false", ["d8p1:" + ref]) for name, ref in types]
        if owner != ["cfg:" + ref for _, ref in types] or refs != expected:
            raise RuntimeError(f"{runtime}: mixed characteristic types changed")


def check_reports(check):
    check_chart_types(check)
    plain = {label: check(label, EDT, source) for label, source in trials.plain_cases()}
    if plain["1111-formatter"] and plain["1111-formatter"] != plain["control-Catalog"]:
        raise RuntimeError("workspace preferences changed generated metadata")
    if plain["1112-search"]:
        config = ET.fromstring(plain["1112-search"]["Configuration.xml"])
        if config.findtext(".//{*}DefaultSearchForm") != "CommonForm.Probe":
            raise RuntimeError("search form reference was lost")
    if plain["1112-choice"]:
        process = ET.fromstring(plain["1112-choice"]["BusinessProcesses/CovTemplate.xml"])
        choice = process.find(".//{*}TabularSection//{*}ChoiceParameters/{*}item")
        if (choice is None or choice.get("name") != "Filter.Kind"
                or choice.findtext("{*}value") != "Enum.Kind.EnumValue.Test"):
            raise RuntimeError("wrong row choice parameter")
    if plain["1118-fill"] and plain["1118-fill"] != plain["control-1118-fill"]:
        raise RuntimeError("undefined section default changed the source tree")
    if plain["control-1118-typed-wide"]:
        path = "ChartsOfCharacteristicTypes/CovTemplate/Ext/Predefined.xml"
        root = ET.fromstring(plain["control-1118-typed-wide"][path])
        names = [node.text for node in root.findall(".//{*}Name")]
        if names != ["Root", "Group", "Leaf"] + [f"Leaf{i}" for i in range(272)]:
            raise RuntimeError("predefined siblings were lost or reordered")
    if plain["control-1118-typed-folders"]:
        path = "ChartsOfCharacteristicTypes/CovTemplate/Ext/Predefined.xml"
        root = ET.fromstring(plain["control-1118-typed-folders"][path])
        leaf = root.find("{*}Item/{*}ChildItems/{*}Item/{*}ChildItems/{*}Item")
        if (leaf is None or leaf.findtext("{*}Name") != "Leaf"
                or not leaf.findtext("{*}Type/{*}Type", "").endswith(":CatalogRef.Probe")):
            raise RuntimeError("typed nested predefined item changed")
    edt = {label: check(label, EDT, source) for label, source in trials.extension_cases()}
    if edt["1121-implicit"]:
        verify_implicit_module(edt["1121-implicit"])

    for label, names in {
        "1113-Extended": ["CommandInterface"],
        "1113-interfaces": ["SessionModule", "CommandInterface", "MainSectionCommandInterface"],
        "1114-Extended": ["Logo"],
        "1114-images": ["Logo", "Splash"],
    }.items():
        if edt[label]:
            xml = ET.fromstring(edt[label]["Configuration.xml"])
            states = [(e.findtext("{*}Property"), e.findtext("{*}State"))
                      for e in xml.findall(".//{*}PropertyState")]
            if states != [(name, "Extended") for name in names]:
                raise RuntimeError(f"{label}: unexpected property states {states}")
    if edt["1120-predefined"]:
        items = ET.fromstring(edt["1120-predefined"]["Catalogs/ProbeCatalog/Ext/Predefined.xml"])
        if [x.text for x in items.findall(".//{*}ExtensionState")] != ["AdoptedCheck"] * 2:
            raise RuntimeError("checked nested item states did not survive conversion")
        owner = ET.fromstring(edt["1120-predefined"]["Catalogs/ProbeCatalog.xml"])
        if any(p.text == "Predefined" for p in owner.findall(".//{*}PropertyState/{*}Property")):
            raise RuntimeError("checked predefined data was incorrectly marked Extended")
    if edt["1120-owned"] and edt["1120-owned"] != edt["control-1120-owned"]:
        raise RuntimeError("owned attribute controls changed the local attribute")
    check_forms(check, "8.3.27.2214", "8.3.27")
    for label, source in trials.sources():
        blob = check(label, BOOT, source)
        if blob:
            back = check(label + "-export", "cf export --platform 8.3.27 input.cf out", blob)
            if back:
                check_external_source(source, back)
    for label, base, source in trials.context_cases():
        built = check(label, CONTEXT, source, base=base)
        if label == "1122-no-purpose" and built:
            export = "cf export --platform 8.3.27 --base-source base input.cfe out"
            tree = check("1122-readback", export, built, base=base)
            if tree:
                config = ET.fromstring(tree["Configuration.xml"])
                if config.findtext(".//{*}ConfigurationExtensionPurpose") != "Patch":
                    raise RuntimeError("extension did not retain the implicit Patch purpose")

    if edt["1122-implicit"]:
        built = check("1122-from-edt", CONTEXT, edt["1122-implicit"], base=trials.owners())
        if built:
            xml = ET.fromstring(edt["1122-implicit"]["Configuration.xml"])
            if xml.findtext(".//{*}ConfigurationExtensionPurpose") != "Patch":
                raise RuntimeError("omitted EDT extension purpose did not resolve to Patch")

    exports = {}
    for label, blob in trials.containers():
        if label in ("1108-80314", "1108-80317", "1109-80317"):
            print(json.dumps({"skipped": label, "reason": "storage code below 80327"}))
            continue
        tree = check(label, EXPORT, blob)
        if tree:
            tree.pop("ConfigDumpInfo.xml", None)
            exports[label] = tree
    if not exports.get("control-216") or any(tree != exports["control-216"] for tree in exports.values()):
        raise RuntimeError("manifest variation changed exported source tree")

    start, added = edt["control-extension"], edt["1116-sparse"]
    if start and added:
        register = added["InformationRegisters/ProbeSparseHistory.xml"]
        if b"GeneratedType" in register:
            raise RuntimeError("sparse conversion introduced generated types")
        base = trials.register_base()
        old = check("control-1116-start", CONTEXT, start, base=base)
        check("control-1116-new", CONTEXT, added, base=base)
        if old:
            load = "cf load --base old.cfe --base-source base src out.cfe"
            updated = check("1116-load", load, added, base=base, previous=old)
            if updated:
                check("1116-missing-base", load, added, base=trials.owners(), previous=old)
                export = "cf export --platform 8.3.27 --base-source base input.cfe out"
                initial = check("1116-export", export, updated, base=base)
                repeated = check("1116-repeat", load, added, base=base, previous=updated)
                if initial and repeated:
                    final = check("1116-repeat-export", export, repeated, base=base)
                    if final:
                        path = "InformationRegisters/ProbeSparseHistory.xml"
                        if initial[path] != final[path] or b"GeneratedType" not in final[path]:
                            raise RuntimeError("adopted register changed or lost its type IDs")


if __name__ == "__main__":
    sys.exit(main())
