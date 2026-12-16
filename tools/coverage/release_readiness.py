"""Report candidate readiness from an explicit checklist and evidence receipts."""
import argparse
import hashlib
import html
import json
from pathlib import Path
import re
import sys
from urllib.parse import urlsplit

from publish_round_trip import SECTIONS


CONTEXT = ("id", "profile", "backend", "before", "input", "operation", "effect")
PASS = {"exact", "equivalent", "expected_refusal"}
OUTCOMES = PASS | {"failed", "skipped", "unconfirmed"}
TOTALS = re.compile(
    r"(xml-cf-xml|xml-file-infobase-xml): sets (\d+), refused (\d+); "
    r"variants compared (\d+), equal (\d+), listed gaps (\d+)"
)


def field(row, name):
    if not isinstance(row, dict) or not isinstance(row.get(name), str) or not row[name].strip():
        raise ValueError(f"missing or invalid {name}")
    return row[name]


def identity(data):
    pair = field(data, "candidate"), field(data, "fixtures")
    if not all(re.fullmatch(r"[0-9a-f]{40}", sha) for sha in pair):
        raise ValueError("expected full candidate and fixtures Git SHAs")
    return pair


def checklist(plan):
    checks = {}
    if not isinstance(plan.get("checks"), list):
        raise ValueError("expected checks array")
    for row in plan["checks"]:
        for key in CONTEXT:
            field(row, key)
        name = row["id"]
        if name in checks:
            raise ValueError(f"duplicate check: {name}")
        if name == "round-trip" and row["backend"] != "offline":
            raise ValueError("round-trip must be an offline aggregate")
        if "not_applicable" in row:
            field(row, "not_applicable")
        if row.get("expect", "success") not in ("success", "refusal"):
            raise ValueError(f"invalid expectation for {name}")
        if name == "round-trip" and row.get("expect") == "refusal":
            raise ValueError("round-trip requires success")
        checks[name] = row
    if not any("not_applicable" not in row for row in checks.values()):
        raise ValueError("no required checks")
    return checks


def local_file(root, link):
    path = root / link
    if (Path(link).anchor or ".." in Path(link).parts
            or not path.resolve().is_relative_to(root) or not path.is_file()):
        raise ValueError("expected an existing evidence file under the checklist directory")
    return path


def round_trip(path, digest):
    raw = path.read_bytes()
    if hashlib.sha256(raw).hexdigest() != digest:
        raise ValueError("round-trip report SHA-256 mismatch")
    data = json.loads(raw)
    for _, section in SECTIONS:
        if not isinstance(data, dict) or not isinstance(data.get(section), list) or not all(
            isinstance(line, str) for line in data[section]
        ):
            raise ValueError(f"invalid round-trip section: {section}")
    if data["regressions"] or data["known"]:
        return "failed", "Есть расхождения или отказы"
    routes = set()
    for line in data["summary"]:
        match = TOTALS.fullmatch(line)
        if not match or match[1] in routes:
            return "unconfirmed", "Некорректная сводка маршрутов"
        routes.add(match[1])
        sets, refused, compared, equal, gaps = map(int, match.groups()[1:])
        if refused or gaps or equal != compared:
            return "failed", line
        if not sets or not compared:
            return "unconfirmed", "Нет измерений"
    if len(routes) != 2:
        return "unconfirmed", "Нет итогов обоих маршрутов"
    return "exact", ""


def measurement(root, check, result):
    aggregate = check["id"] == "round-trip"
    if aggregate:
        if "outcome" in result:
            raise ValueError("round-trip verdict must come from the report")
        link = field(result, "report")
        outcome, reason = round_trip(local_file(root, link), field(result, "sha256"))
    else:
        if "report" in result:
            raise ValueError("a round-trip report cannot verify a separate check")
        outcome = field(result, "outcome")
        if outcome not in OUTCOMES:
            raise ValueError(f"unknown outcome: {outcome}")
        reason = field(result, "reason") if outcome != "exact" else ""
        link = field(result, "evidence")
        url = urlsplit(link)
        if not (url.scheme == "https" and url.hostname and url.username is None):
            path = local_file(root, link)
            # IBCMD_ROUND_TRIP_REPORT accepts an arbitrary filename.
            raw = path.read_bytes()
            try:
                document = json.loads(raw)
            except (UnicodeDecodeError, json.JSONDecodeError):
                if path.suffix.lower() == ".json":
                    raise
            else:
                if isinstance(document, dict) and all(key in document for _, key in SECTIONS):
                    raise ValueError("offline totals cannot prove a database operation")
        refusal = check.get("expect") == "refusal"
        if outcome in PASS and refusal != (outcome == "expected_refusal"):
            outcome, reason = "failed", "Результат противоречит ожиданию"
    if re.search(r"[\s()<>\[\]|\\]", link):
        raise ValueError("use Markdown-safe evidence links")
    return outcome, reason, link


def cell(value):
    return html.escape(" ".join(value.split())).replace("|", "&#124;")


def render(plan, receipts, root, out):
    candidate, fixtures = identity(plan)
    checks = checklist(plan)
    observed = {name: set() for name in checks}
    controls = set()
    for receipt in receipts:
        pair = identity(receipt)
        if pair != (candidate, fixtures):
            controls.add(pair)
            continue
        if not isinstance(receipt.get("results"), list):
            raise ValueError("expected results array")
        for result in receipt["results"]:
            name = field(result, "id")
            if name not in checks or "not_applicable" in checks[name]:
                raise ValueError(f"unexpected check: {name}")
            observed[name].add(measurement(root, checks[name], result))

    rows = []
    required = passed = 0
    for name, check in checks.items():
        attempts = sorted(observed[name])
        if "not_applicable" in check:
            status = "not_applicable"
            detail = cell(check[status])
        else:
            required += 1
            outcomes = {attempt[0] for attempt in attempts}
            if not attempts:
                status = "unconfirmed"
            elif len(outcomes) == 1:
                status = attempts[0][0]
            else:
                status = "failed"
            passed += status in PASS
            detail = " · ".join(
                f"[{outcome}]({link}) {cell(reason)}".rstrip()
                for outcome, reason, link in attempts
            ) or "Нет результата кандидата"
        rows.append(" | ".join([*(cell(check[k]) for k in CONTEXT), status, detail]))

    print("# Готовность кандидата\n", file=out)
    print(f"Кандидат {candidate}\n\nФикстуры {fixtures}\n", file=out)
    for old, corpus in sorted(controls):
        print(f"Вне зачёта — {old} / {corpus}\n", file=out)
    print(f"**Подтверждено {passed}/{required} · Осталось {required - passed}**\n", file=out)
    print("ID | 1С | База | До | Вход | Операция | Ожидание | Итог | Доказательства", file=out)
    print(" | ".join(["---"] * 9), file=out)
    print(*rows, sep="\n", file=out)
    return int(passed != required)


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("checklist", type=Path)
    parser.add_argument("receipts", nargs="*", type=Path)
    args = parser.parse_args(argv)
    try:
        plan = json.loads(args.checklist.read_bytes())
        receipts = (json.loads(path.read_bytes()) for path in args.receipts)
        return render(plan, receipts, args.checklist.resolve().parent, sys.stdout)
    except (OSError, ValueError) as error:
        print(f"release readiness: {error}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    sys.exit(main())
