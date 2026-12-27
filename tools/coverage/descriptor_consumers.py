"""D1 and candidate source sites for #1488. Read committed Git objects only.

Textual audit of the project's rustfmt spelling, including tests inside src.
Function labels are navigation aids. No expansion, type inference or runtime
counts. A parameter without a direct lookup can still forward the resolver.
Base-context calls count under their purpose, parameters under their caller.
Mixed binding sites and resolver factories are reported outside those totals.
"""

import argparse
import json
import os
import re
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
D1 = "345961e33b2f00bce59aa24e93823a5b18fdca43"
C1 = "openspec/changes/add-command-reference-storage/design.md"
IR = "crates/ibcmd-ir/src/"
MODEL = "crates/ibcmd-metadata-model/src/metadata_model/"
CONSUMERS = {"ibcmd-" + name for name in ("ir", "metadata-model", "dump", "metadata-blob", "restructure-engine")}
ROLES = ("storage", "projection", "validation", "adapter")
BASE = {"base_projection": "projection", "base_validation": "validation"}
BINDINGS = ("StoredPicture::from_picture", "package_uuid")


def git(*args):
    return subprocess.check_output(
        ["git", "--no-optional-locks", *args], cwd=ROOT,
        env=dict(os.environ, GIT_NO_LAZY_FETCH="1", GIT_NO_REPLACE_OBJECTS="1"),
    ).decode("utf-8")


def check_kinds(schema, design):
    variants = schema.split("pub enum ValueKind {", 1)[1].split("\n}", 1)[0]
    kinds = set(re.findall(r"^    ([A-Z]\w*)", variants, re.M))
    table = design.split("## ValueKind inventory", 1)[1].split("| --- |", 1)[1].split("\n\n", 1)[0]
    expected = {name for row in table.splitlines() if row.startswith("| ")
                for name in row.split("|")[1].strip().split(", ")}
    if not kinds or kinds != expected:
        raise ValueError(f"C1 ValueKind mismatch: {sorted(kinds ^ expected)}")
    return sorted(kinds)


def role(path, function, source):
    # Classify the boundary, not the word "storage" in its module name.
    if path == MODEL + "ir_codec.rs":
        return "adapter"
    if path == MODEL + "command_references.rs":
        return "validation"
    if path.startswith(IR):
        file = path.removeprefix(IR)
        if file == "brace_codec.rs":
            if function == "encode_configuration_storage" or function.startswith(("encode_form_", "decode_form_")):
                return "adapter"
            return "projection" if function == "subsystem_child_names" else "storage"
        if file in ("command_storage.rs", "service_storage.rs", "type_pattern.rs",
                    "xml_codec.rs", "edt_codec.rs", "edt_codec/properties.rs", "si_project.rs"):
            return "projection"
        if file == "style_codec.rs":
            # In D1 the brace reader needs StyleItem names. With retained
            # StyleUuid the lookup moves to XML/EDT. The reverse lookup is
            # still in the brace writer for incoming names.
            if function == "style_item_name":
                return "projection" if "ColorIr::StyleUuid" in source else "storage"
            if function == "resolve_style_item_uuid" or function.endswith("_brace"):
                return "storage"
            return "projection"
        if file == "typed_value.rs":
            if function == "validate_field_input":
                return "validation"
            if function in ("field_name", "bind_design_time_ref", "bind_metadata_ref", "project_fields",
                            "project_data_path", "project_link", "project_choices", "project_attributes",
                            "project_characteristics") or function.endswith(("_xml", "_edt")):
                return "projection"
            if not function.startswith(("project_", "validate_")):
                return "storage"
        if file == "db_object_codec/fields.rs":
            if function == "read":
                return "storage"
            if function in ("reference", "project", "project_fields", "project_object"):
                return "projection"
        if file == "list_storage.rs" and function in ("project", "child_names"):
            return "projection"
        if file in ("application_codec.rs", "picture_codec.rs", "db_object_codec.rs", "db_object_codec/deferred.rs"):
            return "storage"
    raise ValueError(f"unclassified RefResolver parameter: {path} {function}")


def parameters(path, text, methods):
    labels = {}
    function = None
    for number, line in enumerate(text.splitlines(), 1):
        if line.lstrip().startswith(("fn ", "pub ", "pub(")) and "fn " in line:
            function = line.split("fn ", 1)[1].split("(", 1)[0].split("<", 1)[0]
        if "RefResolver" in line and "dyn " in line and not line.lstrip().startswith("let "):
            if not re.search(r"&dyn (?:ibcmd_ir::)?RefResolver\b", line):
                raise ValueError(f"review resolver signature at {path}:{number}")
            if not function or function in labels:
                raise ValueError(f"ambiguous RefResolver parameter at {path}:{number}")
            labels[function] = dict(file=path, line=number, function=function,
                                    role=role(path, function, text), declaration=line.strip(), calls=[])
        if function in labels:
            labels[function]["calls"].extend(
                [number, name] for name in re.findall(r"\.(\w+)\(", line) if name in methods
            )
    # Check against direct receiver spelling, including wrapped lines.
    received = [name for name in re.findall(r"\bresolver\s*\.(\w+)\(", text) if name in methods]
    if received != [name for row in labels.values() for _, name in row["calls"]]:
        raise ValueError(f"review RefResolver receivers in {path}")
    return list(labels.values())


def inventory(rev, design):
    kinds = check_kinds(git("show", rev + ":crates/ibcmd-format-schema/src/lib.rs"), design)
    trait = git("show", rev + ":" + IR + "ir.rs").split("pub trait RefResolver {", 1)[1].split("\n}", 1)[0]
    methods = re.findall(r"^    fn (\w+)\(", trait, re.M)
    sites = git("grep", "-nwE", "IrObject|RefResolver|indexed_resolver|from_picture|package_uuid",
                rev, "--", "crates/*/src/*.rs", "src/*.rs")
    result = classify(sites.splitlines(), lambda path: git("show", rev + ":" + path), methods)
    consumers = result["ir_object"]
    if consumers.keys() != CONSUMERS:
        raise ValueError(f"C1 IrObject consumers changed: {sorted(consumers.keys() ^ CONSUMERS)}")
    return dict(revision=rev, value_kinds=kinds, resolver_methods=methods, **result)


def classify(hits, source, methods):
    consumers, implementations, files = {}, [], set()
    factories, factory_calls, locals_, bindings = [], [], [], []
    for hit in hits:
        _, path, line, text = hit.split(":", 3)
        if re.search(r"\bIrObject\b", text):
            crate = path.split("/")[1] if path.startswith("crates/") else "src"
            consumers.setdefault(crate, set()).add(path)
        site = dict(file=path, line=int(line), declaration=text.strip())
        if text.strip().startswith("impl ") and "RefResolver for " in text:
            implementations.append(site)
        if re.search(r"-> impl (?:ibcmd_ir::)?RefResolver\b", text):
            if path != MODEL + "ir_codec.rs" or "fn indexed_resolver()" not in text:
                raise ValueError(f"unclassified RefResolver factory: {site}")
            factories.append(dict(**site, role="adapter"))
        elif "indexed_resolver()" in text:
            factory_calls.append(dict(**site, role="adapter"))
        if "RefResolver" in text and "dyn " in text:
            if text.strip().startswith("let "):
                if path != MODEL + "ir_codec.rs":
                    raise ValueError(f"unclassified local RefResolver: {site}")
                locals_.append(dict(**site, role="adapter"))
            else:
                files.add(path)
        for name in BINDINGS:
            if path.startswith(IR) and name + "(" in text and "fn " not in text:
                if path not in (IR + "brace_codec.rs", IR + "command_storage.rs", IR + "service_storage.rs"):
                    raise ValueError(f"unclassified binding site: {site}")
                layer = "storage" if path == IR + "brace_codec.rs" else "projection"
                bindings.append(dict(**site, target=name, role=layer))
    rows = [row for path in sorted(files) for row in parameters(path, source(path), methods)]
    counts = {layer: dict(parameters=0, direct_sites=0) for layer in ROLES}
    contexts = []
    for row in rows:
        counts[row["role"]]["parameters"] += 1
        for number, method in row["calls"]:
            layer = BASE.get(method, row["role"])
            counts[layer]["direct_sites"] += 1
            if method in BASE:
                contexts.append(dict(file=row["file"], function=row["function"], line=number,
                                     method=method, role=layer))
    return dict(ir_object={k: sorted(v) for k, v in consumers.items()},
                implementations=implementations, counts=counts, parameters=rows,
                factories=factories, factory_calls=factory_calls, local_bindings=locals_,
                identity_bindings=bindings, base_context=contexts)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--revision", default="HEAD")
    revision = git("rev-parse", "--verify", "--end-of-options", parser.parse_args().revision + "^{commit}").strip()
    contract = git("show", revision + ":" + C1)
    print(json.dumps(dict(contract=C1, baseline=inventory(D1, contract), candidate=inventory(revision, contract))))
