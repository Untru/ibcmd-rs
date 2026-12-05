"""Replay eight measured first-publication interruptions through the public CLI.

Read-only planning is the default. The only configuration executable is a
clean-commit/hash-bound ibcmd-rs. Restore the complete, sealed archive into one
uniquely owned PostgreSQL database per case; never recreate a native signing
or licensing row. No platform binary is needed. No raw snapshots are copied
into the receipt directory. See evidence/postgres-native-repair-20261203.md.
"""

import argparse
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import uuid
import zlib

sys.dont_write_bytecode = True
SPEC = importlib.util.spec_from_file_location(
    "own_sql_custody", Path(__file__).with_name("own-retained-registry-sql.py")
)
OWN = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(OWN)
SQL = OWN.SQL
LAB = OWN.LAB
PROFILES = SQL.fixture.PROFILES
PG_RESTORE = SQL.PG.with_name("pg_restore.exe")
GROUPS = {
    "mixed": ("native-pg-repair-controls-a669ad9bd1",
              "62f98c7acbaf26c4bbdb74823031a9e049f794ae5cb066fed7d167c482f24879"),
    "seeded": ("native-pg-repair-seeded-controls-af7383edf9",
               "3afd0c3dd00aee58e1f3621f02c98ffe399b40b8ce31919dd773628e3a69e5f2"),
}
CASES = {"mixed-structure": ("mixed", "structure", 100),
         "mixed-commit": ("mixed", "commit", 200),
         "seeded-data": ("seeded", "data", 200),
         "seeded-commit": ("seeded", "commit", 200)}
SERVICE = ("config", "configsave", "params", "files")
REQUIRE = SQL.require
SHA = SQL.fixture.sha


def load(path):
    return SQL.read_json(path.read_text(encoding="utf-8-sig"))


def digest(value):
    return hashlib.sha256(SQL.canonical(value).encode("utf8")).hexdigest()


def require_file(path, expected):
    REQUIRE(OWN.path_identity(path)[0] == path.resolve(strict=True)
            and path.is_file() and SHA(path) == expected, "frozen evidence changed")
    return path


def frozen(profile, case):
    group, phase, status = CASES[case]
    folder, index_sha = GROUPS[group]
    source = LAB / folder
    REQUIRE(OWN.path_identity(source)[0].parent == OWN.path_identity(LAB)[0],
            "oracle root escaped lab")
    index = load(require_file(source / "run-index.json", index_sha))
    entries = [entry for entry in index if entry["profile"] == profile]
    REQUIRE(len(entries) == 1 and entries[0]["status"] == "complete"
            and not entries[0]["remaining_owned_databases"], "incomplete oracle")
    source = source / profile
    OWN.path_identity(source)
    manifest = load(require_file(source / "manifest.json", entries[0]["sha256"]))
    observed = manifest["interruption"][phase]
    REQUIRE(manifest["status"] == "complete" and observed["observed"]
            and observed["terminated"] and observed["statuses"] == [status],
            "interruption was not independently captured")
    state = "interrupt-" + phase
    archive = require_file(source / (state + ".dump"), observed["capture_dump_sha256"])
    snapshots = {label: require_file(source / (label + "-snapshot.json"),
                                    manifest["snapshots"][label]["sha256"])
                 for label in (state, state + "-default-after", "applied")}
    return {"profile": profile, "case": case, "archive": archive,
            "archive_sha256": observed["capture_dump_sha256"],
            "manifest_sha256": entries[0]["sha256"], "snapshots": snapshots}


def portable_columns(snapshot):
    # A logical restore allocates the target DB name and relation OIDs. Within
    # one own case we compare raw identities exactly, not this projection.
    names = {row["table_catalog"] for row in snapshot["columns"]}
    REQUIRE(len(names) == 1, "ambiguous database catalog identity")
    original = names.pop()
    return [{key: "<database>" if key.endswith("_catalog") and value == original
             else value for key, value in row.items()} for row in snapshot["columns"]]


def across_restores(snapshot):
    return {**snapshot, "columns": portable_columns(snapshot),
            "relations": [{k: v for k, v in row.items() if k not in ("oid", "relfilenode")}
                          for row in snapshot["relations"]]}


def service(snapshot, table):
    rows = {}
    for row in snapshot["services"][table]:
        key = (row["name"], row["part"])
        REQUIRE(key not in rows, "duplicate physical service part")
        rows[key] = (row["attributes"], row["size"], row["hex"])
    return rows


def logical(snapshot, table, wanted):
    streams = {}
    for (name, part), (attributes, size, payload) in service(snapshot, table).items():
        if wanted(name):
            streams.setdefault(name, []).append((part, attributes, size, bytes.fromhex(payload)))
    result = {}
    for name, parts in streams.items():
        parts.sort()
        packed = b"".join(item[3] for item in parts)
        REQUIRE([item[0] for item in parts] == list(range(len(parts)))
                and all(item[1] == 0 and item[2] == len(packed) for item in parts),
                "incomplete logical service stream")
        decoder = zlib.decompressobj(-15)
        plain = decoder.decompress(packed) + decoder.flush()
        REQUIRE(decoder.eof and not decoder.unused_data and not decoder.unconsumed_tail,
                "invalid logical service stream")
        result[name] = hashlib.sha256(plain).hexdigest()
    return result


def continuation_facts(after, native, before):
    old = before["physical"]
    added = set(after["physical"]) - set(old)
    expected = set(native["physical"]) - set(old)
    params = lambda name: name == "DBNames" or name.endswith(".si")
    eds = lambda name: name.startswith("EDB_")
    return {
        "schema_exact": after["dbschema"] == native["dbschema"],
        "storage_exact": after["schema_storage"] == native["schema_storage"],
        "new_application_rows_exact": added == expected and all(
            after["physical"][k] == native["physical"][k] for k in added),
        "old_core_rows_preserved": all(after["physical"].get(k) == v for k, v in old.items()),
        "old_relation_ids_preserved": all(row in after["relations"] for row in before["relations"]),
        "column_catalog_exact": portable_columns(after) == portable_columns(native),
        "index_catalog_exact": after["indexes"] == native["indexes"],
        "config_payloads_exact": all(service(after, house) == service(native, house)
                                     for house in ("config", "configsave")),
        "logical_si_names_exact": logical(after, "params", params) == logical(native, "params", params),
        "logical_eds_exact": logical(after, "files", eds) == logical(native, "files", eds),
    }


class Case(OWN.OwnCase):
    def __init__(self, args, root, plan):
        self.plan = plan
        self.database_oid = None
        source = plan["archive"].parent
        super().__init__(args, root, "postgres",
                         (plan["profile"], plan["case"], source, source,
                          {"source": {}}, {"source": {}}, None))
        self.allowed_executables |= {PG_RESTORE.resolve(strict=True)}
        self.receipt.update(comparison_mode="frozen-native-continuation",
                            archive_sha256=plan["archive_sha256"],
                            native_manifest_sha256=plan["manifest_sha256"],
                            free_before_case=shutil.disk_usage(LAB).free)
        self.record()

    def custody(self, label, db, cleanup=False):
        REQUIRE(db is self.own_db, "unexpected database target")
        super().custody(label, db, cleanup)
        oid = self.pg(label + "-oid", "postgres",
                      f"SELECT oid::text FROM pg_database WHERE datname='{db.name}';",
                      cleanup=cleanup)
        REQUIRE(re.fullmatch(r"[0-9]+", oid), "owned database OID absent")
        if self.database_oid is None:
            self.database_oid = oid
            self.receipt["owned_targets"]["candidate"]["oid"] = oid
            self.record()
        REQUIRE(oid == self.database_oid, "owned database was replaced")

    def archive_restore(self):
        db = self.own_db
        archive = require_file(self.plan["archive"], self.plan["archive_sha256"])
        self.create(db)
        self.custody("archive-restore-custody", db)
        self.call("archive-restore", [PG_RESTORE, "-w", "-h", "127.0.0.1",
                  "-p", SQL.PG_PORT, "-U", "postgres", "--exit-on-error",
                  "--single-transaction", "--dbname=" + db.name, archive])
        require_file(archive, self.plan["archive_sha256"])

    def capture_raw(self, label):
        db = self.own_db
        self.custody(label + "-custody", db)
        REQUIRE(self.pg(label + "-idle-before", "postgres",
                        f"SELECT count(*) FROM pg_stat_activity WHERE datname='{db.name}' "
                        "AND backend_type='client backend';") == "0", "owned DB has external clients")
        def query(name, statement):
            return self.pg(label + "-" + name, db.name, statement, hash_only=True)

        raw = {"relations": SQL.read_json(query("relations",
            """SELECT coalesce(json_agg(row_to_json(x) ORDER BY relname),'[]'::json)
            FROM (SELECT relname,oid::bigint,relkind,relpersistence,relfilenode::bigint
            FROM pg_class WHERE relnamespace='public'::regnamespace AND relkind IN ('r','p')) x""")),
               "services": {}, "physical": {}}
        for table in SERVICE:
            raw["services"][table] = SQL.read_json(query(table,
                f"""SELECT coalesce(json_agg(json_build_object('name',filename::text,
                'part',partno,'creation',to_char(creation,'YYYY-MM-DD"T"HH24:MI:SS.US AD'),
                'modified',to_char(modified,'YYYY-MM-DD"T"HH24:MI:SS.US AD'),
                'attributes',attributes,'size',datasize,'hex',encode(binarydata,'hex'))
                ORDER BY filename,partno),'[]'::json) FROM public.{table}"""))
        raw["dbschema"] = query("dbschema", "SELECT encode(serializeddata,'hex') FROM public.dbschema")
        raw["schema_storage"] = SQL.read_json(query("schemastorage",
            """SELECT coalesce(json_agg(json_build_object('id',schemaid,'status',status,
            'current',encode(currentschema,'hex'),'created',encode(newgencreated,'hex'),
            'dropped',encode(newgendropped,'hex')) ORDER BY schemaid),'[]'::json)
            FROM public.schemastorage"""))
        raw["columns"] = SQL.read_json(query("columns",
            """SELECT coalesce(json_agg(row_to_json(x) ORDER BY table_name,ordinal_position),'[]'::json)
            FROM information_schema.columns x WHERE table_schema='public'"""))
        raw["indexes"] = SQL.read_json(query("indexes",
            """SELECT coalesce(json_agg(row_to_json(i) ORDER BY tablename,indexname),'[]'::json)
            FROM pg_indexes i WHERE schemaname='public'"""))
        tables = [r["relname"] for r in raw["relations"]
                  if r["relname"] not in (*SERVICE, "dbschema", "schemastorage")]
        REQUIRE(tables and all(re.fullmatch(r"[a-zA-Z_][a-zA-Z_0-9]*", t) for t in tables),
                "unclassified physical relation spelling")
        statement = " UNION ALL ".join(
            f"""SELECT '{t}' AS name, coalesce(jsonb_agg(to_jsonb(x) ORDER BY to_jsonb(x)::text),
            '[]'::jsonb) AS data FROM public."{t}" x""" for t in tables)
        raw["physical"] = {r["name"]: r["data"] for r in SQL.read_json(query("rows",
            "SELECT coalesce(json_agg(row_to_json(t) ORDER BY name),'[]'::json) FROM (" + statement + ") t"))}
        REQUIRE(self.pg(label + "-idle-after", "postgres",
                        f"SELECT count(*) FROM pg_stat_activity WHERE datname='{db.name}' "
                        "AND backend_type='client backend';") == "0", "owned DB has external clients")
        self.receipt["snapshots"][label] = digest(raw)
        self.record()
        return raw

    def public_apply(self, label, rehearsal=False):
        path = self.run / (label + "-report.json")
        flags = ["--rehearse"] if rehearsal else []
        self.config(label, self.own_db, "config", "apply", "--dynamic=disable", "--force",
                    "--report=" + str(path), *flags)
        report = load(path)
        REQUIRE(report["ok"] and report["apply"]["rehearsal"] == rehearsal,
                "CLI did not attest requested operation")
        REQUIRE(report["apply"]["executed"] == (not rehearsal and not report["nothing_to_apply"]),
                "incorrect CLI execution acknowledgement")
        return report

    def run_case(self):
        names = self.plan["snapshots"]
        original, repaired, native = (load(path) for path in names.values())
        self.archive_restore()
        before = self.capture_raw("before")
        REQUIRE(across_restores(before) == across_restores(original), "archive/live preimage differs")
        self.config("repair", self.own_db, "config", "repair")
        stage = self.capture_raw("after-repair")
        REQUIRE(across_restores(stage) == across_restores(repaired), "repair native postimage differs")
        REQUIRE(all(row in before["relations"] for row in stage["relations"]),
                "repair altered surviving relation identity")
        self.config("repair-repeat", self.own_db, "config", "repair")
        REQUIRE(self.capture_raw("repair-repeat-state") == stage, "repeat repair mutated state")
        trial = self.public_apply("rehearsal", rehearsal=True)
        REQUIRE(not trial["nothing_to_apply"] and self.capture_raw("after-rehearsal") == stage,
                "rehearsal did not preserve exact raw preimage")
        applied = self.public_apply("apply")
        REQUIRE(not applied["nothing_to_apply"], "continuation did not publish")
        artifact = Path(applied["apply"]["recovery_dir"])
        root = self.run / "candidate-data" / "config-apply-recovery"
        REQUIRE(OWN.path_identity(artifact)[0].parent == OWN.path_identity(root)[0],
                "recovery artifact escaped owned case")
        self.receipt["apply_recovery_sha256"] = SHA(artifact / "manifest.json")
        postimage = self.capture_raw("applied-state")
        facts = continuation_facts(postimage, native, stage)
        self.receipt["continuation_facts"] = facts
        self.record()
        REQUIRE(all(facts.values()), "native measured continuation facts differ")
        self.config("check", self.own_db, "config", "check")
        REQUIRE(self.capture_raw("checked-state") == postimage, "check mutated state")
        REQUIRE(self.public_apply("repeat")["nothing_to_apply"]
                and self.capture_raw("repeat-state") == postimage, "repeat apply is not exact no-op")
        db = self.own_db
        self.custody("recover-custody", db)
        self.call("recover", [self.args.binary, "postgres-config-recover", artifact,
                  "--db-server=127.0.0.1:" + SQL.PG_PORT, "--db-name=" + db.name,
                  "--db-user=postgres"], own=True)
        REQUIRE(self.capture_raw("recovered-state") == stage, "raw recovery differs")
        self.receipt["success"] = True
        self.record()

    def cleanup(self):
        try:
            if self.own_db.created:
                db = self.own_db
                self.custody("size-custody", db, cleanup=True)
                size = self.pg("owned-database-bytes", "postgres",
                               f"SELECT pg_database_size('{db.name}')::text;", cleanup=True)
                REQUIRE(re.fullmatch(r"[0-9]+", size), "database size unavailable")
                self.receipt["owned_database_bytes_before_drop"] = int(size)
        except Exception as error:
            self.receipt["database_size_error"] = str(error)
            self.receipt["success"] = False
        finally:
            self.record()
            super().cleanup()
            self.receipt["free_after_case"] = shutil.disk_usage(LAB).free
            self.record()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--binary", required=True, type=Path)
    parser.add_argument("--binary-sha256", required=True)
    parser.add_argument("--commit", required=True)
    parser.add_argument("--profile", action="append", choices=PROFILES)
    parser.add_argument("--case", action="append", choices=CASES)
    parser.add_argument("--execute", action="store_true")
    parser.add_argument("--confirm-owned-targets", action="store_true")
    args = parser.parse_args()
    REQUIRE(__debug__ and os.name == "nt" and LAB.resolve(strict=True).drive.upper() == "F:",
            "expected local laboratory and assertions enabled")
    plans = [frozen(profile, case) for profile in PROFILES for case in CASES
             if (not args.profile or profile in args.profile) and (not args.case or case in args.case)]
    peak = SQL.GIB + len(plans) * 16 * SQL.MIB
    free = shutil.disk_usage(LAB).free
    print(json.dumps({"cases": len(plans), "free_bytes": free,
                      "reserve_bytes": SQL.RESERVE, "peak_bytes": peak,
                      "eligible": free >= SQL.RESERVE + peak, "native_invocations": 0}))
    if not args.execute:
        return 0
    REQUIRE(args.confirm_owned_targets and free >= SQL.RESERVE + peak, "cleanup/reserve guard")
    args.binary = args.binary.resolve(strict=True)
    REQUIRE(args.binary.name.lower().startswith("ibcmd-rs") and args.binary.suffix.lower() == ".exe"
            and SHA(args.binary) == args.binary_sha256.lower(), "sealed own binary required")
    env = {key: value for key, value in os.environ.items()
           if not key.upper().startswith(("IBCMD_", "V8", "ONEC", "JAVA_", "JDK_", "EDT_"))}
    env["PATH"] = ""
    build = json.loads(subprocess.check_output([str(args.binary), "build-info"], env=env, timeout=30))
    REQUIRE(build.get("commit") == args.commit and build.get("dirty") is False,
            "candidate build identity differs")
    REQUIRE(PG_RESTORE.is_file() and SQL.PG.is_file() and SQL.PS.is_file(), "SQL tools missing")
    args.native27 = args.native85 = args.binary
    args.sqlcmd = None
    root = LAB / ("own-pg-repair-cli-" + uuid.uuid4().hex)
    root.mkdir()
    index = {"planned": len(plans), "build_info": build, "binary_sha256": SHA(args.binary),
             "native_invocations": 0, "cases": [], "complete": False}
    SQL.save(root / "manifest.json", index)
    for plan in plans:
        SQL.reserve()
        case = Case(args, root, plan)
        try:
            case.run_case()
        except Exception as error:
            case.receipt.update(success=False, error=str(error))
            case.record()
        finally:
            case.cleanup()
        index["cases"].append({"profile": case.profile, "case": case.case,
                               "success": case.receipt.get("success", False),
                               "cleanup": case.receipt["cleanup"],
                               "receipt_sha256": SHA(case.run / "manifest.json")})
        SQL.save(root / "manifest.json", index)
        if not OWN.cleanup_complete(case.receipt):
            index["stopped_reason"] = "previous cleanup not confirmed"
            SQL.save(root / "manifest.json", index)
            return 1
    index["complete"] = True
    SQL.save(root / "manifest.json", index)
    print("manifest", root / "manifest.json", SHA(root / "manifest.json"))
    return 0 if all(row["success"] for row in index["cases"]) else 1


if __name__ == "__main__":
    raise SystemExit(main())
