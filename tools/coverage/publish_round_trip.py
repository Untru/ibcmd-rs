"""Render a focused round-trip receipt without hiding a failed verdict."""
import html
import json
import os
from pathlib import Path
import sys

SECTIONS = (
    ("New or changed regressions", "regressions"),
    ("Resolved gaps", "resolved"),
    ("Known gaps still present", "known"),
    ("Scope and totals", "summary"),
)


def publish(path, out):
    try:
        result = json.loads(path.read_text(encoding="utf-8"))
        if not isinstance(result, dict):
            raise ValueError("expected a report object")
        for _, key in SECTIONS:
            lines = result.get(key)
            if not isinstance(lines, list) or not all(isinstance(line, str) for line in lines):
                raise ValueError(f"invalid {key} section")
        if not result["summary"]:
            raise ValueError("missing scope and totals")
    except (OSError, ValueError) as error:
        print("\nNo complete round-trip report. Inspect job errors and logs.", file=out)
        print(f"round-trip report: {error}", file=sys.stderr)
        return 1

    for label, key in SECTIONS:
        lines = result[key]
        marker = " open" if key in ("regressions", "summary") else ""
        print(f"\n<details{marker}><summary>{label}: {len(lines)}</summary>\n<pre>", file=out)
        print(html.escape("\n".join(lines[:40])), file=out)
        if len(lines) > 40:
            print(f"… {len(lines) - 40} more in the report artifact", file=out)
        print("</pre></details>", file=out)
    return int(bool(result["regressions"]))


if __name__ == "__main__":
    with open(os.environ["GITHUB_STEP_SUMMARY"], "a", encoding="utf-8") as output:
        sys.exit(publish(Path(sys.argv[1]), output))
