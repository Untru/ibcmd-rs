"""Prioritise XML witnesses for #577 without changing the coverage snapshot."""
import argparse
import hashlib
import json
from pathlib import Path
import xml.etree.ElementTree as ET

import edt_matrix as matrix
from trial_model import MD, observe, properties_in


# Exact controls selected in tests/coverage_round_trip.rs. A synthetic round
# trip only suggests a probe. It cannot establish platform applicability.
FORM_PROBES = {
    "Form.Button.commandUniqueness=false",
    "Form.Button.pictureLocation=Right",
    "Form.Button.representationInContextMenu=OnlyInContextMenu",
    "Form.Button.shape=Oval",
    "Form.CheckBoxField.threeState=true",
    "Form.CalendarField.calendarNavigation=false",
    "Form.CalendarField.enableStartDrag=true",
    "Form.FormattedDocumentField.output=Disable",
    "Form.InputField.allowMultipleValuesDuplicates=true",
    "Form.ProgressBarField.orientation=Vertical",
    "Form.ProgressBarField.verticalStretch=true",
    "Form.TextDocumentField.output=Disable",
    "Form.TrackBarField.autoMaxHeight=false",
    "Form.TrackBarField.orientation=Vertical",
    "Form.TrackBarField.verticalStretch=true",
}
DIMENSION_FIELDS = {
    "InformationRegister.Dimension." + field for field in
    ("typeReductionMode", "indexing", "mainFilter", "denyIncompleteValues",
     "fullTextSearch", "dataHistory")
}


def split(keys):
    return {"properties": sorted(k for k in keys if "=" not in k),
            "values": sorted(k for k in keys if "=" in k)}


def direct_witnesses(root, index, edition, roles):
    """Use the declaring object's Properties. Children can differ from their parent."""
    ns = "{" + MD + "}"
    if root.tag != ns + "MetaDataObject":
        return
    belonging = {}
    for node in root.iter():
        props = node.find(ns + "Properties")
        if props is None or not node.get("uuid"):
            continue
        marker = props.find(ns + "ObjectBelonging")
        if marker is not None and marker.text == "Adopted":
            role = "adopted"
        elif marker is None and props.find(ns + "ExtendedConfigurationObject") is None:
            role = "own"
        else:
            continue
        for prop in props:
            belonging[prop] = role
    for key, literals, prop in properties_in(root, index, edition):
        if prop in belonging:
            direct = roles[belonging[prop]]
            direct.add(key)
            if prop.text in literals and len(prop) == 0:
                direct.add(f"{key}={prop.text}")


def extension_roles(roots, index, edition, expected, inventory):
    roles = {"own": set(), "adopted": set()}
    seen = set()
    for root in roots:
        seen.update(observe(root, index, edition))
        direct_witnesses(root, index, edition, roles)
    if seen != expected:
        raise ValueError(f"extension XML differs from the report for {edition}")
    # Configuration.xml is the adopted root of an extension. This excludes
    # its direct properties only from the own-object scope, never from CFE.
    excluded = {k for k in inventory if k.startswith("Configuration.Configuration.")}
    invalid = excluded & roles["own"]
    if invalid:
        raise ValueError(f"own extension root is inapplicable: {min(invalid)}")
    direct = {"own": split(roles["own"]), "adopted": split(roles["adopted"]),
              "unattributed": split(seen - roles["own"] - roles["adopted"])}
    return direct, {"own": {**split(excluded), "source": "src/extension/root.rs: properties (Adopted)"}}


def record_measured_xml(sources, root, index, edition, source):
    roles = {"own": set(), "adopted": set()}
    direct_witnesses(root, index, edition, roles)
    for key in observe(root, index, edition):
        entry = sources.setdefault(key, {"source": source, "roles": {}})
        for role, keys in roles.items():
            if key in keys:
                entry["roles"].setdefault(role, source)


def measured_examples(group, index, edition):
    """Independent XML, outside the native folders counted by edt_matrix."""
    if group != "8.3.27.2214/extension":
        return {}
    # tests/extension_adopted.rs and tests/extension_export.rs give the
    # exact build. The v85_extension trees are 8.5.1.1529, not 8.5.1.1150.
    sources = {}
    for case in ("adopted/props_all", "adopted/document_children", "adopted/kinds",
                 "adopted/form_events", "adopted/form_events_shared",
                 "extension_roots/values", "extension_roots/spellings"):
        folder = matrix.ROOT / "tests/fixtures/external" / case
        for path in sorted(folder.rglob("*.xml"), key=Path.as_posix):
            record_measured_xml(sources, ET.parse(path).getroot(), index, edition,
                                path.relative_to(matrix.ROOT).as_posix())
    sources.setdefault("InformationRegister.Dimension.indexing=Index", {
        "source": "openspec/changes/add-extension-dimension-index/evidence/keys.md", "roles": {}})
    return sources


def classify(seen, missing, sources):
    needed = missing & sources.keys()
    unknown = missing - needed
    probes = {key: "form_profile_model_trials" for key in FORM_PROBES & unknown}
    for key in unknown:
        if key.partition("=")[0] in DIMENSION_FIELDS and "=" in key:
            probes[key] = "dimension_pairwise_model_trials"
    # Retain the key ordering within each evidence tier, without counting
    # combinations or treating the other literals of a property as tested.
    candidates = [{"key": key, "action": "add_example", **sources[key]}
                  for key in sorted(needed)]
    candidates.extend({"key": key, "action": "verify",
                       "source": "tests/coverage_round_trip.rs: " + probes[key]}
                      for key in sorted(probes))
    return {"observed": split(seen), "needs_example": split(needed),
            "unknown": split(unknown), "inapplicable": {}, "candidates": candidates}


def analyse(report):
    snapshot = json.loads(matrix.SNAPSHOT.read_text(encoding="utf-8"))
    rows = [json.loads(line) for line in matrix.REGISTRY.read_text(encoding="utf-8").splitlines()]
    digest = hashlib.sha256()
    groups = {}
    cases = {}
    for build, edition in matrix.BUILDS.items():
        index, inventory, properties, unresolved = matrix.profile(rows, build, edition, digest)
        for package in ("configuration", "extension"):
            name = f"{build}/{package}"
            data = report["xml_only"][name]
            missing = set(data["missing"])
            if data["edition"] != edition or not missing <= inventory or len(missing) != len(data["missing"]):
                raise ValueError(f"wrong edition or unknown inventory key in {name}")
            seen = inventory - missing
            if any(key.partition("=")[0] not in seen for key in seen):
                raise ValueError(f"observed value without its property in {name}")
            totals = matrix.counts(seen, index, inventory, properties)
            if any(data[k] != v for k, v in totals.items()) or data["unresolved_domains"] != unresolved:
                raise ValueError(f"inconsistent inventory counts or domains in {name}")
            cases[name] = sorted(seen)
            details = classify(seen, missing, measured_examples(name, index, edition))
            if package == "extension":
                folders = (matrix.CORPUS / build).glob("extensions/*/native")
                roots = (ET.parse(path).getroot() for folder in folders for path in folder.rglob("*.xml"))
                details["direct_metadata"], details["inapplicable"] = extension_roles(
                    roots, index, edition, seen, inventory)
            groups[name] = dict(edition=edition, **totals, unresolved_domains=unresolved, **details)
    if groups.keys() != report["xml_only"].keys():
        raise ValueError("unexpected XML groups")
    if report["model"] != digest.hexdigest():
        raise ValueError("report does not match the local registry")
    errors = matrix.regressions(snapshot, {"model": report["model"], "cases": cases})
    if errors:
        raise ValueError("\n".join(errors))
    return {"model": report["model"], "groups": groups}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("report", type=Path)
    args = parser.parse_args()
    try:
        result = analyse(json.loads(args.report.read_text(encoding="utf-8")))
    except (KeyError, ValueError, OSError) as error:
        parser.error(str(error))
    print(json.dumps(result, indent=2, sort_keys=True))
