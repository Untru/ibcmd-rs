"""Compare the #1437 owner/property keys with the #1472 scalar controls offline."""
from collections import Counter
import csv
import json
from pathlib import Path

import property_map as pm

REFERENCE = ("BusinessProcess", "Task")
WRAPPER = ("CommonForm", "UseStandardCommands")
HELP = ("Subsystem", "IncludeHelpInContents")


def historical():
    with Path(__file__).with_suffix(".tsv").open(encoding="utf-8", newline="") as data:
        return pm.index_inventory(csv.DictReader(data, delimiter="\t"))


def compare(history, current):
    groups = Counter(row["metaread"] for row in history.values())
    if (len({owner for owner, _ in history}) != pm.HISTORY["classes"]
            or groups != {k: pm.HISTORY[k] for k in ("exact", "cond", "name", "type")}):
        raise ValueError("historical inventory drift")
    shared = history.keys() & current.keys()
    added = current.keys() - history.keys()
    removed = history.keys() - current.keys()
    if removed != {REFERENCE} or not pm.PILOT.issubset(shared):
        raise ValueError(f"historical control drift: {sorted(removed)}")
    if Counter(owner for owner, _ in added) != {"ExchangePlan": 8, "InformationRegister": 10}:
        raise ValueError(f"new control drift: {sorted(added)}")

    # Both MetaTree nodes describe one XML property under different guards.
    # Keep their association even though the scalar map cites only the second.
    if (history[HELP]["line"], history[HELP]["conditions"]) != ("57925|57952", "57907|57933"):
        raise ValueError("historical Subsystem.IncludeHelpInContents contexts changed")
    for key, old in history.items():
        if key == REFERENCE:
            if (old["field_id"], old["metaread"], old["line"], old["conditions"]) != (
                    "BusinessProcess.Task", "exact", "55179", "-"):
                raise ValueError("BusinessProcess.Task reference changed")
            continue
        row = current[key]
        if (old["field_id"], old["context"]) != (row["field_id"], row["context"]):
            raise ValueError(f"{key}: FieldId or context changed")
        line, conditions = ("57952", "57933") if key == HELP else (old["line"], old["conditions"])
        if (row["metaread"], row["line"], row["conditions"]) != (old["metaread"], line, conditions):
            raise ValueError(f"{key}: MetaTree node or conditions changed")
    wrappers = {key for key, row in current.items() if row["context"] == "wrapper.commands"}
    if wrappers != {WRAPPER}:
        raise ValueError(f"wrapper drift: {sorted(wrappers)}")
    return {
        "historical": len(history),
        "current": len(current),
        "shared": len(shared),
        "shared_by_context": Counter(current[key]["context"] for key in shared),
        "historical_only_reference": history[REFERENCE]["field_id"],
        "current_only": [".".join(key) for key in sorted(added)],
    }


if __name__ == "__main__":
    print(json.dumps(compare(historical(), pm.inventory()), indent=2, sort_keys=True))
