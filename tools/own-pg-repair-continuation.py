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
    receipt = manifest["cases"][state + "-default"]
    removals = sorted(receipt["removed_relations"])
    REQUIRE(receipt["repair_exit"] == 0 and receipt["after_status"] == [100]
            and removals == sorted(observed["ng_names"]),
            "repair oracle does not identify exact removed pending generation")
    native_before = relation_map(load(snapshots[state]))
    native_after = relation_map(load(snapshots[state + "-default-after"]))
    REQUIRE(set(native_after) == set(native_before) - set(removals),
            "sealed native relation census disagrees with its removal receipt")
    return {"profile": profile, "case": case, "archive": archive,
            "archive_sha256": observed["capture_dump_sha256"],
            "manifest_sha256": entries[0]["sha256"], "snapshots": snapshots,
            "expected_removals": removals}


def relation_map(snapshot):
    relation_rows = snapshot["relations"]
    result = {row["relname"]: row for row in relation_rows}
    REQUIRE(len(result) == len(relation_rows), "duplicate physical relation")
    return result


def repair_relation_facts(before, repaired, expected_removals):
    old, new = relation_map(before), relation_map(repaired)
    removed = sorted(set(old) - set(new))
    added = sorted(set(new) - set(old))
    survivors = set(old) & set(new)
    return {
        "expected_removed_relations": sorted(expected_removals),
        "actual_removed_relations": removed,
        "unexpected_added_relations": added,
        "exact_removal_set": removed == sorted(expected_removals),
        "no_added_relations": not added,
        "surviving_relation_ids_exact": all(old[name] == new[name] for name in survivors),
    }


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
    def __init__(self, args, root, root_identity, plan, peak):
        # Construction itself does not touch the file system or the database.
        # prepare() owns the uniquely created case path before creating any
        # children; main can account for and prune a partially prepared case.
        self.plan = plan
        self.root_identity = root_identity
        self.peak = peak
        self.database_oid = None
        self.args, self.backend, self.profile = args, "postgres", plan["profile"]
        self.case = plan["case"]
        self.run = root / f"postgres-{self.profile}-{self.case}"
        self.temp = self.run / "tmp"
        self.case_identity = None
        self.prepared = False
        self.create_attempted = False
        self.native_db, self.own_db = SQL.Owned("postgres"), SQL.Owned("postgres")
        self.allowed_executables = frozenset(path.resolve(strict=True) for path in
                                             (args.binary, SQL.PG, SQL.PS, PG_RESTORE))
        self.env = dict(os.environ, TEMP=str(self.temp), TMP=str(self.temp),
                        LANG="en_US.UTF-8", PGPORT=SQL.PG_PORT, PGCONNECTTIMEOUT="5",
                        PGCLIENTENCODING="UTF8")
        self.receipt = {
            "backend": self.backend, "profile": self.profile, "case": self.case,
            "comparison_mode": "frozen-native-continuation", "native_invocations": 0,
            "archive_sha256": plan["archive_sha256"],
            "native_manifest_sha256": plan["manifest_sha256"],
            "free_before_case": shutil.disk_usage(LAB).free,
            "steps": [], "snapshots": {}, "cleanup": {},
            "owned_targets": {"candidate": {"database": self.own_db.name, "directory": None}},
        }

    def prepare(self):
        REQUIRE(OWN.path_identity(self.run.parent) == self.root_identity
                and self.root_identity[0].parent == OWN.path_identity(LAB)[0],
                "case parent is not the unique owned lab run")
        REQUIRE(not self.run.exists() and not self.run.is_symlink(), "case path already exists")
        REQUIRE(not self.own_db.directory.exists() and not self.own_db.directory.is_symlink(),
                "unexpected disposable SQL directory")
        REQUIRE(shutil.disk_usage(LAB).free >= SQL.RESERVE + self.peak,
                "reserve plus peak required before case preparation")
        self.run.mkdir()
        self.case_identity = OWN.path_identity(self.run)
        REQUIRE(self.case_identity[0].parent == self.root_identity[0], "case path escaped lab run")
        self.temp.mkdir()
        self.record()
        self.prepared = True

    def create(self, db):
        REQUIRE(self.prepared and db is self.own_db and not self.create_attempted
                and OWN.path_identity(self.run) == self.case_identity,
                "unexpected creation target")
        REQUIRE(shutil.disk_usage(LAB).free >= SQL.RESERVE + self.peak,
                "reserve plus peak required before database creation")
        self.create_attempted = True
        self.receipt["owned_targets"]["candidate"]["creation_attempted"] = True
        self.record()
        self.bind_pg("create-cluster")
        REQUIRE(re.fullmatch(r"ibcmd817_registry_[0-9a-f]{8}", db.name), "invalid owned PG target")
        REQUIRE(self.pg("create-absence", "postgres",
                        f"SELECT count(*) FROM pg_database WHERE datname='{db.name}';") == "0",
                "prospective database already exists")
        # One successful administrative session must acknowledge CREATE and
        # return its OID. If either part is unproven, cleanup may verify
        # absence but must never adopt whatever later appears under the name.
        oid = self.pg("create-with-oid", "postgres",
                      f"CREATE DATABASE {db.name}; "
                      f"SELECT oid::text FROM pg_database WHERE datname='{db.name}';")
        REQUIRE(re.fullmatch(r"[1-9][0-9]*", oid), "creation OID not acknowledged")
        self.database_oid = oid
        db.created = True
        self.receipt["owned_targets"]["candidate"]["oid"] = oid
        self.record()
        self.custody("created-custody", db)

    def custody(self, label, db, cleanup=False):
        REQUIRE(db is self.own_db and db.created and self.database_oid is not None,
                "unproven database creation identity; no custody adoption")
        super().custody(label, db, cleanup)
        oid = self.pg(label + "-oid", "postgres",
                      f"SELECT oid::text FROM pg_database WHERE datname='{db.name}';",
                      cleanup=cleanup)
        REQUIRE(re.fullmatch(r"[0-9]+", oid), "owned database OID absent")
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
        relation_facts = repair_relation_facts(before, stage, self.plan["expected_removals"])
        self.receipt["repair_relation_facts"] = relation_facts
        self.record()
        REQUIRE(relation_facts["exact_removal_set"] and relation_facts["no_added_relations"]
                and relation_facts["surviving_relation_ids_exact"],
                "repair changed a surviving relation or deviated from the measured removal set")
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

    def cleanup_partial(self, persist):
        """No SQL was started; account for exactly the newly owned directory."""
        receipt = {"case_path": str(self.run), "status": "not_created",
                   "database": self.own_db.name, "database_created": False,
                   "free_before_cleanup": shutil.disk_usage(LAB).free}
        try:
            REQUIRE(not self.prepared and not self.create_attempted,
                    "partial cleanup cannot encompass a database operation")
            if self.case_identity is None:
                # A path may exist after failed mkdir or unproven identity
                # readback. Do not acquire a new identity retroactively.
                REQUIRE(not self.run.exists() and not self.run.is_symlink(),
                        "unproven partial case path retained")
            else:
                identity, inventory = OWN.scratch_inventory(self.run, self.root_identity)
                REQUIRE(identity == self.case_identity, "partially created case identity changed")
                receipt.update(status="planned", bytes=inventory["bytes"])
                persist(receipt)
                guard = subprocess.run(
                    [str(SQL.PS), "-NoProfile", "-NonInteractive", "-Command",
                     OWN.scratch_process_guard_script([identity[0]])],
                    stdin=subprocess.DEVNULL, capture_output=True, timeout=60,
                    creationflags=subprocess.CREATE_NO_WINDOW)
                REQUIRE(guard.returncode == 0, "partial case process guard refused")
                OWN.remove_verified_scratch(self.run, self.root_identity, identity)
                receipt["status"] = "removed_verified"
        except Exception as error:
            receipt.update(status="retained_blocked", error=str(error))
            if "bytes" not in receipt:
                receipt.update(bytes=None, size_unverified="path custody not established")
        finally:
            receipt["free_after_cleanup"] = shutil.disk_usage(LAB).free
            persist(receipt)
        return receipt["status"] in ("not_created", "removed_verified")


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
    root_identity = OWN.path_identity(root)
    index = {"planned": len(plans), "build_info": build, "binary_sha256": SHA(args.binary),
             "native_invocations": 0, "cases": [], "complete": False}
    SQL.save(root / "manifest.json", index)
    for plan in plans:
        free = shutil.disk_usage(LAB).free
        entry = {"profile": plan["profile"], "case": plan["case"],
                 "free_before_case": free, "reserve_bytes": SQL.RESERVE,
                 "peak_bytes": peak, "success": False,
                 "case_path": str(root / f"postgres-{plan['profile']}-{plan['case']}")}
        index["cases"].append(entry)
        SQL.save(root / "manifest.json", index)
        if free < SQL.RESERVE + peak:
            index["stopped_reason"] = "reserve plus peak unavailable before next case"
            entry["cleanup"] = {"status": "no resources created"}
            SQL.save(root / "manifest.json", index)
            return 1
        case = None
        cleanup_ok = False
        interrupted = False
        try:
            case = Case(args, root, root_identity, plan, peak)
            case.prepare()
            case.run_case()
        except (Exception, KeyboardInterrupt) as error:
            entry["error"] = str(error) or type(error).__name__
            interrupted = isinstance(error, KeyboardInterrupt)
            if case is not None:
                case.receipt.update(success=False, error=entry["error"])
                if case.prepared:
                    case.record()
        finally:
            try:
                if case is None:
                    # __init__ is intentionally non-mutating.
                    entry["cleanup"] = {"status": "no resources created"}
                    cleanup_ok = True
                elif not case.prepared:
                    def persist_partial(receipt):
                        entry["cleanup"] = receipt
                        SQL.save(root / "manifest.json", index)
                    cleanup_ok = case.cleanup_partial(persist_partial)
                else:
                    entry["case_path"] = str(case.run)
                    entry["owned_targets"] = case.receipt["owned_targets"]
                    SQL.save(root / "manifest.json", index)
                    case.cleanup()
                    entry.update(success=case.receipt.get("success", False),
                                 cleanup=case.receipt["cleanup"],
                                 receipt_sha256=SHA(case.run / "manifest.json"))
                    cleanup_ok = OWN.cleanup_complete(case.receipt)
            except Exception as error:
                entry["cleanup_error"] = str(error)
                entry["success"] = False
                cleanup_ok = False
            entry["free_after_case"] = shutil.disk_usage(LAB).free
            SQL.save(root / "manifest.json", index)
        if not cleanup_ok or interrupted:
            index["stopped_reason"] = "previous cleanup not confirmed"
            if interrupted and cleanup_ok:
                index["stopped_reason"] = "interrupted; previous cleanup confirmed"
            SQL.save(root / "manifest.json", index)
            return 1
    index["complete"] = True
    SQL.save(root / "manifest.json", index)
    print("manifest", root / "manifest.json", SHA(root / "manifest.json"))
    return 0 if all(row["success"] for row in index["cases"]) else 1


if __name__ == "__main__":
    raise SystemExit(main())
