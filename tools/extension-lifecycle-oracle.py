"""Compact #817 native extension lifecycle oracle. Dry-run by default.

Never creates/adopts a native signature. The authored unsigned CFE is tested
with supported native commands only; native refusal is retained, not bypassed.
All command outputs, new databases, caches and receipts live under F:. SQL
graph bytes only traverse memory and are reduced to hashes before persistence.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import uuid

LAB = Path("F:/ibcmd-autonomy-817")
FROZEN = LAB / "extension-list-controls-20261203-rootfooter"
PS = Path("C:/Windows/System32/WindowsPowerShell/v1.0/powershell.exe")
PG = Path("C:/Program Files/PostgreSQL/18.1-2.1C/bin/psql.exe")
PG_ROOT = LAB / "pg-ddl/cluster-native"
SEED = LAB / "ibcmd-rs-26322258d-repair-sealed.exe"
SEED_SHA = "ce34512ea55ce1dc4d1b2b4cb676d642be6a69bf8a3046dac2837f8877e9aa2d"
SQL_PROBE = LAB / "sql_probe.ps1"
SQL_PROBE_SHA = "ce5f9b5392a4b094bc753530822edfd8e31c10e390f606148883aee8b1a7b601"
MSSQL_CENSUS = Path(__file__).with_name("extension-lifecycle-mssql-census.ps1")
PROFILES = ("8.3.27.2214", "8.5.1.1529")
PURPOSES = ("patch", "customization", "add-on")
PEERS = ("OracleKeep", "OracleVictim", "OracleStage", "OracleSecond")
UNSIGNED_NAMES = {"patch": "OracleUnsignedPatch", "customization": "OracleUnsignedCustom", "add-on": "OracleUnsignedAddon"}
FROZEN_HASHES = {"run-index.json": "f2e761545b0756cc08796e53af1766df9ae5951a0afd02255366eb9a25337346", "flag-index.json": "f2e02fbf8cd0eb64c76bd20dbdf758affbc736ad3d541d4daa2d44784cc7a1eb", "frozen-index.json": "05b31fc44b51566f7eddf4e1d4b949ddc9f78755625cfd8a2b26a711365ed5f1"}
MARKER = "ibcmd-extension-lifecycle-oracle-v1"

def sha(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()

def sha_bytes(data):
    return hashlib.sha256(data).hexdigest()

def require(condition, message):
    if not condition:
        raise RuntimeError(message)

def reserve(backend):
    gib = 15 if backend == "file" else 20
    require(shutil.disk_usage(LAB).free >= gib * 1024**3, f"F: reserve below {gib} GiB for {backend}")

def write_json(path, value):
    # Each receipt update uses a sibling under the same owned F directory.
    temp = path.with_suffix(path.suffix + ".tmp")
    temp.write_text(json.dumps(value, ensure_ascii=False, indent=2, sort_keys=True), encoding="utf8")
    temp.replace(path)

def tree_hashes(root):
    return {p.relative_to(root).as_posix(): sha(p) for p in sorted(root.rglob("*")) if p.is_file()}

def active_rows(snapshot):
    return {r["name"]: r for r in snapshot["extension_graph"]["registry"] if r["table"] == "active"}

def graph_differences(before, after):
    b, a = before["tables"], after["tables"]
    bg, ag = before["extension_graph"], after["extension_graph"]
    bp = {(r["table"], r["name"]): r for r in bg["cas"]}
    ap = {(r["table"], r["name"]): r for r in ag["cas"]}
    breg, areg = active_rows(before), active_rows(after)
    app = {n for n in set(b) | set(a) if re.match(r"_?(reference|document|inforg|accumrg|accnt|consts\d)", n, re.I) and (b.get(n, {}).get("rows", 0) or a.get(n, {}).get("rows", 0))}
    return {
        "changed_tables": sorted(n for n in set(b) | set(a) if b.get(n) != a.get(n)),
        "changed_catalog": before.get("catalog") != after.get("catalog"),
        "added_cas": sorted([list(k) for k in ap.keys() - bp.keys()]),
        "removed_cas": sorted([list(k) for k in bp.keys() - ap.keys()]),
        "changed_retained_cas": sorted([list(k) for k in bp.keys() & ap.keys() if bp[k] != ap[k]]),
        "added_extensions": sorted(areg.keys() - breg.keys()),
        "removed_extensions": sorted(breg.keys() - areg.keys()),
        "retained_registry": {n: breg[n] == areg[n] for n in sorted(breg.keys() & areg.keys())},
        "active_references_before": bg["active_references"], "active_references_after": ag["active_references"],
        "application_records_observed": sorted(app),
        "application_records_unchanged": bool(app) and all(b.get(n) == a.get(n) for n in app),
    }

# PostgreSQL uses a single read-only repeatable snapshot. Only graph rows are
# transferred into process memory; every other row is hashed server-side.
PG_CENSUS = r"""BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY;
SELECT format('SELECT json_build_object(''kind'',''table'',''name'',%L,''rows'',count(*),''row_hashes'',coalesce(json_agg(h ORDER BY h),''[]''::json)) FROM (SELECT encode(sha256(convert_to(row_to_json(r)::text,''UTF8'')),''hex'') h FROM ONLY public.%I r)s;',relname,relname) FROM pg_class WHERE relnamespace='public'::regnamespace AND relkind='r' ORDER BY relname
\gexec
SELECT json_build_object('kind','catalog','class',encode(sha256(convert_to(coalesce(string_agg(row_to_json(c)::text,E'\n' ORDER BY c.relname),''),'UTF8')),'hex')) FROM (SELECT relname,oid,relfilenode,relkind FROM pg_class WHERE relnamespace='public'::regnamespace ORDER BY relname)c;
SELECT json_build_object('kind','catalog','columns',encode(sha256(convert_to(coalesce(string_agg(row_to_json(c)::text,E'\n' ORDER BY c.table_name,c.ordinal_position),''),'UTF8')),'hex')) FROM information_schema.columns c WHERE table_schema='public';
SELECT json_build_object('kind','catalog','indexes',encode(sha256(convert_to(coalesce(string_agg(row_to_json(i)::text,E'\n' ORDER BY i.tablename,i.indexname),''),'UTF8')),'hex')) FROM pg_indexes i WHERE schemaname='public';
SELECT json_build_object('kind','graph','registry',coalesce((SELECT json_agg(s) FROM (
SELECT 'active' AS "table",_extname::text AS name,encode(_idrref,'hex') AS id_hex,encode(_extensionzippedinfo,'hex') AS zipped_hex,encode(sha256(convert_to(row_to_json(r)::text,'UTF8')),'hex') AS row_sha256 FROM ONLY public._extensionsinfo r
UNION ALL SELECT 'ngs',_extname::text,encode(_idrref,'hex'),encode(_extensionzippedinfo,'hex'),encode(sha256(convert_to(row_to_json(r)::text,'UTF8')),'hex') FROM ONLY public._extensionsinfongs r)s),'[]'::json),'cas',coalesce((SELECT json_agg(s) FROM (
SELECT 'active' AS "table",filename::text AS name,partno AS part_no,datasize AS data_size,attributes,encode(binarydata,'hex') AS packed_hex FROM ONLY public.configcas
UNION ALL SELECT 'stage',filename::text,partno,datasize,attributes,encode(binarydata,'hex') FROM ONLY public.configcassave)s),'[]'::json));
COMMIT;
"""

class Case:
    def __init__(self, root, args, backend, profile, label):
        reserve(backend)
        self.args, self.backend, self.profile = args, backend, profile
        self.run = root / f"{backend}-{profile}-{label}"
        self.run.mkdir()
        data = root / f"native-data-{profile}"
        data.mkdir(exist_ok=True)
        temp = self.run / "tmp"
        temp.mkdir()
        self.env = dict(os.environ, TEMP=str(temp), TMP=str(temp), LANG="ru_RU.UTF-8", PGPORT="35818", PGCLIENTENCODING="UTF8", PGCONNECT_TIMEOUT="5")
        self.native = Path("C:/Program Files/1cv8") / profile / "bin/ibcmd.exe"
        self.data = ["--data=" + str(data)]
        self.conn = []
        self.uid = uuid.uuid4().hex[:8]
        self.db = ("ibcmd817_extlife_" if backend == "pg" else "ibcmd_rs_autonomy_817_") + self.uid
        self.sql_dir = LAB / "sql" / self.uid
        self.owned = False
        self.manifest = {"backend": backend, "profile": profile, "label": label, "native_sha256": sha(self.native), "helper_sha256": args.helper_sha256, "source_commit": args.source_commit, "steps": [], "snapshots": {}, "diffs": {}, "cleanup": False, "acceptance": {}}
        self.last_snapshot = None
        self.save()

    def save(self):
        write_json(self.run / "manifest.json", self.manifest)

    def call(self, label, command, *, stdin=None, expected=0, sensitive=False, cleanup=False, own=False):
        if not cleanup:
            reserve(self.backend)
        require(not any(s["label"] == label for s in self.manifest["steps"]), "duplicate receipt label")
        env = self.env.copy()
        if own:
            env["PATH"] = ""
            for key in list(env):
                if key.upper().startswith(("V8", "ONEC", "IBCMD_", "JAVA_", "JDK_", "EDT_")):
                    del env[key]
        p = subprocess.run([str(x) for x in command], cwd=self.run, env=env, input=stdin, stdin=subprocess.DEVNULL if stdin is None else None, capture_output=True, timeout=180, creationflags=subprocess.CREATE_NO_WINDOW)
        rec = {"label": label, "args": [str(x) for x in command], "rc": p.returncode, "stdout_sha256": sha_bytes(p.stdout), "stderr_sha256": sha_bytes(p.stderr), "hash_only": sensitive, "stdin_sha256": sha_bytes(stdin) if stdin is not None else None}
        if not sensitive:
            (self.run / (label + ".stdout")).write_bytes(p.stdout)
            (self.run / (label + ".stderr")).write_bytes(p.stderr)
        self.manifest["steps"].append(rec)
        self.save()
        print(self.backend, self.profile, label, p.returncode, flush=True)
        if expected is not None:
            require(p.returncode == expected, f"{label} failed; inspect exact receipt")
        return p

    def pg(self, label, database, sql, *, sensitive=False, cleanup=False):
        require(re.fullmatch(r"postgres|ibcmd817_extlife_[0-9a-f]{8}", database), "unowned PostgreSQL target")
        return self.call(label, [PG, "-w", "-h", "127.0.0.1", "-p", "35818", "-U", "postgres", "-d", database, "-X", "-v", "ON_ERROR_STOP=1", "-A", "-t", "-q", "-f", "-"], stdin=sql.encode("utf8"), sensitive=sensitive, cleanup=cleanup).stdout.decode("utf8").strip()

    def bound(self, label, cleanup=False):
        require(Path(self.pg(label, "postgres", "SHOW data_directory;", cleanup=cleanup)).resolve() == PG_ROOT.resolve(), "PostgreSQL cluster identity differs")

    def sql_helper(self, label, operation, cleanup=False):
        require(self.sql_dir.resolve() == LAB.resolve()/"sql"/self.uid and self.sql_dir.parent.resolve()==LAB.resolve()/"sql", "MSSQL path mismatch")
        return self.call(label, [PS, "-NoProfile", "-File", SQL_PROBE, "-Operation", operation, "-Database", self.db, "-Directory", self.sql_dir], cleanup=cleanup)

    def initialize(self):
        if self.backend == "file":
            db = self.run / "db"
            db.mkdir()
            self.conn = ["--db-path=" + str(db)]
            self.native_call("initialize", "infobase", "create", "--create-database", "--locale=ru_RU")
            self.owned = True
        else:
            if self.backend == "pg":
                self.bound("cluster-before")
                require(self.pg("db-absent", "postgres", f"SELECT count(*) FROM pg_database WHERE datname='{self.db}';") == "0", "PostgreSQL database exists")
                self.pg("db-create", "postgres", f"CREATE DATABASE {self.db};")
                self.owned = True
                self.conn = ["--dbms=PostgreSQL", "--db-server=127.0.0.1", "--db-name="+self.db, "--db-user=postgres"]
                own_conn = ["--dbms=PostgreSQL", "--db-server=127.0.0.1:35818", "--db-name="+self.db, "--db-user=postgres"]
            else:
                self.sql_dir.mkdir()
                self.sql_helper("db-create", "create")
                self.owned = True
                self.conn = ["--dbms=MSSQLServer", "--db-server=localhost", "--db-name="+self.db]
                own_conn = self.conn + ["--trust-server-certificate"]
            self.call("initialize", [SEED, "infobase", "create", "--create-database", "--locale=ru_RU", "--platform="+self.profile, *own_conn], own=True)
        if self.args.main_cf:
            self.native_call("main-load", "infobase", "config", "load", self.args.main_cf)
            self.native_call("main-apply", "infobase", "config", "apply", "--dynamic=disable")
        initial = self.snapshot("initial")
        require(not initial["extension_graph"]["registry"], "new base has unexpected extension registry")
        self.native_call("main-generation-initial", "infobase", "config", "generation-id", expected=None)

    def native_call(self, label, *args, expected=0, file_read=False):
        if any(str(arg).lower() in ('import', 'export', 'load', 'save') for arg in args):
            raise RuntimeError('Native configuration/extension source I/O is disabled')
        if self.backend == "pg" and not file_read and label != "initialize":
            self.bound(label + "-cluster")
        if self.backend == "mssql" and not file_read:
            self.sql_helper(label+"-custody","inspect")
        return self.call(label, [self.native, *args, *(self.conn if not file_read else []), *self.data], expected=expected)

    def snapshot(self, label):
        reserve(self.backend)
        if self.backend == "file":
            p = self.call(label+"-census", [self.args.helper, "snapshot-file", self.run/"db/1Cv8.1CD"], own=True, sensitive=True)
            census = json.loads(p.stdout)
        elif self.backend == "pg":
            self.bound(label+"-cluster-census")
            lines = [json.loads(x) for x in self.pg(label+"-pg-census", self.db, PG_CENSUS, sensitive=True).splitlines() if x]
            graph = [x for x in lines if x["kind"] == "graph"]
            require(len(graph) == 1, "missing exact PostgreSQL graph")
            # Raw data is transferred only in memory to the hash-only helper.
            p = self.call(label+"-graph", [self.args.helper, "graph-json"], stdin=json.dumps({"registry": graph[0]["registry"], "cas": graph[0]["cas"]}).encode("utf8"), own=True, sensitive=True)
            census = {"tables": {x["name"]: {"rows": x["rows"], "row_hashes": x["row_hashes"]} for x in lines if x["kind"] == "table"}, "catalog": {k:v for x in lines if x["kind"] == "catalog" for k,v in x.items() if k != "kind"}, "extension_graph": json.loads(p.stdout)}
        else:
            p = self.call(label+"-mssql-census", [PS, "-NoProfile", "-File", MSSQL_CENSUS, "-Database", self.db, "-Directory", self.sql_dir, "-Helper", self.args.helper, "-HelperSha256", self.args.helper_sha256], sensitive=True)
            census = json.loads(p.stdout.decode("utf8-sig"))
        path = self.run / (label + ".snapshot.json")
        write_json(path, census)
        self.manifest["snapshots"][label] = sha(path)
        if self.last_snapshot:
            previous_label, previous = self.last_snapshot
            self.manifest["diffs"][previous_label + "->" + label] = graph_differences(previous, census)
        self.last_snapshot = label, census
        self.save()
        return census

    def ext(self, label, verb, name=None, *flags, expected=0):
        return self.native_call(label, "infobase", "config", "extension", verb, *(["--name="+name] if name else []), *flags, expected=expected)

    def config(self, label, verb, name, *flags, expected=0):
        return self.native_call(label, "infobase", "config", verb, "--extension="+name, *flags, expected=expected)

    def query(self, label, name):
        self.ext(label+"-info", "info", name, expected=None)
        return self.config(label+"-generation", "generation-id", name, expected=None)

    def cleanup(self):
        if not self.owned or self.backend == "file":
            self.manifest["cleanup"] = "File image retained in owned F lab" if self.owned else "no owned database"
            self.save()
            return
        if self.backend == "pg":
            self.bound("cluster-cleanup", cleanup=True)
            require(self.pg("db-clients", "postgres", f"SELECT count(*) FROM pg_stat_activity WHERE datname='{self.db}';", cleanup=True) == "0", "owned PostgreSQL database still has clients; retained")
            self.pg("db-drop", "postgres", f"DROP DATABASE {self.db};", cleanup=True)
            require(self.pg("db-dropped", "postgres", f"SELECT count(*) FROM pg_database WHERE datname='{self.db}';", cleanup=True) == "0", "owned PostgreSQL database was not dropped")
        else:
            self.sql_helper("db-drop", "drop", cleanup=True)
        self.manifest["cleanup"] = True
        self.save()

def change_version_and_template(case, name, suffix, add_shared=False):
    source = case.run / (suffix + "-native-export")
    case.config(suffix+"-export", "export", name, source)
    edited = case.run / (suffix + "-edited")
    shutil.copytree(source, edited)
    configuration = edited / "Configuration.xml"
    original = configuration.read_bytes()
    text = original.decode("utf-8-sig")
    text, n = re.subn(r"<Version\s*/>|<Version>[^<]*</Version>", "<Version>1.0.0.1</Version>", text)
    require(n == 1, "unexpected native version field")
    if add_shared:
        template = name + "_SharedText"
        require(text.count("</ChildObjects>") == 1, "unexpected native child listing")
        text = text.replace("</ChildObjects>", f"<CommonTemplate>{template}</CommonTemplate>\n\t\t</ChildObjects>")
        target = edited / "CommonTemplates"
        body = target / template / "Ext"
        body.mkdir(parents=True)
        dialect = "2.20" if case.profile == PROFILES[0] else "2.21"
        (target / f"{template}.xml").write_bytes(f'''<?xml version="1.0" encoding="UTF-8"?>\n<MetaDataObject xmlns="http://v8.1c.ru/8.3/MDClasses" version="{dialect}"><CommonTemplate uuid="{uuid.uuid4()}"><Properties><Name>{template}</Name><Synonym/><Comment/><TemplateType>TextDocument</TemplateType></Properties></CommonTemplate></MetaDataObject>\n'''.encode("utf8"))
        (body / "Template.txt").write_bytes(b"\xef\xbb\xbfClean-room shared extension body.\r\n")
    configuration.write_bytes((b"\xef\xbb\xbf" if original.startswith(b"\xef\xbb\xbf") else b"") + text.encode("utf8"))
    write_json(case.run / (suffix + "-source-tree.json"), tree_hashes(edited))
    case.config(suffix+"-import", "import", name, edited)
    return case.snapshot(suffix+"-staged")

def native_create(case, peers):
    for name, purpose in peers:
        case.ext("create-"+name, "create", name, "--name-prefix="+name+"_", "--purpose="+purpose)
        snapshot = case.snapshot("created-"+name)
        require(name in active_rows(snapshot), "native create did not register extension")
        case.query("created-"+name, name)

def native_stage_delete(case):
    native_create(case, [(PEERS[0],"add-on"),(PEERS[2],"customization")])
    before_stage = change_version_and_template(case, PEERS[2], "stage-delete")
    p = case.ext("delete-staged", "delete", PEERS[2], expected=None)
    after_stage = case.snapshot("deleted-staged")
    case.manifest["acceptance"]["staged_delete"] = {"rc": p.returncode, "removed_active": PEERS[2] not in active_rows(after_stage), "had_prepared_stage": any(s["owner"]==PEERS[2] for s in before_stage["extension_graph"]["stages"]), "stage_remaining": [s["owner"] for s in after_stage["extension_graph"]["stages"]],"peer_exact":active_rows(before_stage).get(PEERS[0])==active_rows(after_stage).get(PEERS[0]),"complete_graphs":before_stage["extension_graph"]["classified"] and after_stage["extension_graph"]["classified"]}
    case.query("retained-peer", PEERS[0])
    case.save()

def native_delete(case, shared_body=False):
    native_create(case, [(PEERS[0],"add-on"),(PEERS[1],"patch")])
    if shared_body:
        for name in PEERS[:2]:
            change_version_and_template(case, name, "shared-"+name, True)
            case.config("apply-"+name, "apply", name, "--dynamic=disable")
            case.snapshot("applied-"+name)
    before = case.snapshot("before-named")
    require(before["extension_graph"]["classified"] and not before["extension_graph"]["stages"],"named-delete control is not a complete settled graph")
    shared = sorted(h for h, owners in before["extension_graph"]["active_references"].items() if PEERS[0] in owners and PEERS[1] in owners)
    p = case.ext("delete-named", "delete", PEERS[1], expected=None)
    named = case.snapshot("deleted-named")
    keep_before, keep_after = active_rows(before).get(PEERS[0]), active_rows(named).get(PEERS[0])
    removed=PEERS[1] not in active_rows(named)
    retained_shared=bool(shared) and all(PEERS[0] in named["extension_graph"]["active_references"].get(h, []) for h in shared)
    case.manifest["acceptance"]["named_delete"] = {"rc": p.returncode, "removed_active": removed, "peer_registry_exact": keep_before == keep_after, "measured_shared_digests": shared, "shared_digests_still_owned": retained_shared, "shared_gate_proven": p.returncode==0 and removed and keep_before==keep_after and retained_shared and named["extension_graph"]["classified"]}
    case.query("retained-peer", PEERS[0])
    if p.returncode != 0 or not removed or not named["extension_graph"]["classified"] or named["extension_graph"]["stages"]:
        case.save()
        return
    case.ext("delete-named-repeat", "delete", PEERS[1], expected=None)
    case.snapshot("deleted-named-repeat")
    case.ext("create-second", "create", PEERS[3], "--name-prefix="+PEERS[3]+"_", "--purpose=customization")
    before_all = case.snapshot("before-all")
    require(all(r["name"] in PEERS for r in before_all["extension_graph"]["registry"]), "unexpected name before --all")
    require(len(active_rows(before_all))>=2 and before_all["extension_graph"]["classified"] and not before_all["extension_graph"]["stages"],"all-delete control lacks complete settled peer graph")
    p = case.ext("delete-all", "delete", None, "--all", expected=None)
    after_all = case.snapshot("after-all")
    case.manifest["acceptance"]["all_delete"] = {"rc":p.returncode,"active_empty":not active_rows(after_all),"stage_empty":not after_all["extension_graph"]["stages"],"unreferenced_cas":after_all["extension_graph"]["unreferenced_active_rows"]}
    case.native_call("main-generation-final", "infobase", "config", "generation-id", expected=None)
    case.save()

def unsigned(case, purpose):
    name = UNSIGNED_NAMES[purpose]
    artifact = case.run / "unsigned.cfe"
    p = case.call("generate-unsigned", [case.args.helper, "generate", case.profile, purpose, name, artifact], own=True)
    authored = json.loads(p.stdout)
    require(authored["descriptor_bytes"] == 0 and sha(artifact) == authored["cfe_sha256"], "authored unsigned artifact identity differs")
    write_json(case.run / "unsigned-artifact.json", authored)
    file_export = case.run / "native-file-export"
    read = case.native_call("native-file-read", "infobase", "config", "export", "--file="+str(artifact), file_export, expected=None, file_read=True)
    require(sha(artifact)==authored["cfe_sha256"],"authored CFE changed during native read")
    result = {"file_read_rc": read.returncode, "native_load_acceptance": False, "active_unsigned_exact": False}
    case.manifest["acceptance"]["unsigned"] = result
    case.save()
    if read.returncode != 0:
        return
    write_json(case.run / "native-file-tree.json", tree_hashes(file_export))
    load = case.config("native-load", "load", name, artifact, expected=None)
    require(sha(artifact)==authored["cfe_sha256"],"authored CFE changed during native load")
    staged = case.snapshot("native-load-postimage")
    result["load_rc"] = load.returncode
    case.save()
    if load.returncode != 0:
        return
    case.query("loaded", name)
    check = case.config("native-check-loaded", "check", name, expected=None)
    result["check_loaded_rc"] = check.returncode
    case.save()
    if check.returncode != 0:
        return
    apply = case.config("native-apply", "apply", name, "--dynamic=disable", expected=None)
    applied = case.snapshot("native-apply-postimage")
    result["apply_rc"] = apply.returncode
    case.save()
    if apply.returncode != 0:
        return
    generation = case.query("applied", name)
    check = case.config("native-check-applied", "check", name, expected=None)
    db_export = case.run / "native-db-export"
    export = case.config("native-db-export", "export", name, db_export, expected=None)
    row = active_rows(applied).get(name, {})
    if export.returncode == 0:
        actual = tree_hashes(db_export)
        expected = tree_hashes(file_export)
        result["source_equal_without_inventory"] = {k:v for k,v in actual.items() if k != "ConfigDumpInfo.xml"} == {k:v for k,v in expected.items() if k != "ConfigDumpInfo.xml"}
        write_json(case.run / "native-db-tree.json", actual)
    generation_ids=re.findall(rb"(?<![0-9a-f])[0-9a-f]{40}(?![0-9a-f])",generation.stdout.lower())
    generation_matches=generation.returncode==0 and len(generation_ids)==1 and generation_ids[0].decode()==row.get("active_root")
    children_match={x["logical"]:x["sha1"] for x in row.get("children",[])}=={x["logical"]:x["sha1"] for x in authored["children"]}
    after_read=case.snapshot("native-post-readback")
    unchanged=after_read==applied
    accepted=check.returncode==0 and export.returncode==0 and generation_matches and applied["extension_graph"]["classified"] and bool(row) and result.get("source_equal_without_inventory",False) and unchanged
    result.update({"check_applied_rc":check.returncode,"export_rc":export.returncode,"native_load_acceptance":accepted,"active_root":row.get("active_root"),"active_descriptor_bytes":row.get("manifest_descriptor_bytes"),"generation_matches_active":generation_matches,"readback_unchanged":unchanged,"active_children_match_authored":children_match,"active_unsigned_exact":accepted and row.get("active_root")==authored["manifest_sha1"] and row.get("manifest_descriptor_bytes")==0 and children_match and not applied["extension_graph"]["stages"],"native_generation_output_sha256":sha_bytes(generation.stdout)})
    require(sha(artifact) == authored["cfe_sha256"], "authored CFE changed during native read")
    case.save()

def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--execute", action="store_true", help="requires explicit custody confirmation and free-space gate")
    parser.add_argument("--confirm-owned-targets", action="store_true")
    parser.add_argument("--backend", choices=("file", "pg", "mssql", "all"), default="file")
    parser.add_argument("--profile", choices=(*PROFILES,"both"), default="both")
    parser.add_argument("--case", choices=("native-delete","native-staged-delete","native-shared-delete","unsigned","all"), default="all")
    parser.add_argument("--purpose", choices=(*PURPOSES,"all"), default="all")
    parser.add_argument("--helper", type=Path)
    parser.add_argument("--helper-sha256")
    parser.add_argument("--source-commit")
    parser.add_argument("--main-cf", type=Path, help="optional small authored main fixture already on F:")
    parser.add_argument("--main-cf-sha256")
    args = parser.parse_args()
    if args.execute:
        parser.error('Native configuration/extension source I/O is disabled; use ibcmd-rs and frozen native references only.')
    require(LAB.resolve().drive.upper()=="F:", "F lab unavailable")
    for name, expected in FROZEN_HASHES.items():
        require(sha(FROZEN/name)==expected, "existing frozen oracle identity differs: "+name)
    backends = ("pg","mssql","file") if args.backend=="all" else (args.backend,)
    profiles = PROFILES if args.profile=="both" else (args.profile,)
    purposes = PURPOSES if args.purpose=="all" else (args.purpose,)
    labels = (["native-delete","native-staged-delete","native-shared-delete"] if args.case=="all" else [args.case] if args.case!="unsigned" else []) + (["unsigned-"+p for p in purposes] if args.case in ("unsigned","all") else [])
    plan = {"mode":"execute" if args.execute else "dry-run", "lab":str(LAB),"free_gib":round(shutil.disk_usage(LAB).free/1024**3,2),"frozen_receipt_hashes":FROZEN_HASHES,"cases":[{"backend":b,"profile":v,"case":l,"reserve_gib":15 if b=="file" else 20} for b in backends for v in profiles for l in labels],"note":"No native process or new path in dry-run. Native-free creation/delete stay refused until complete positive measured acceptance; native rewriting an unsigned manifest is not unsigned direct publication proof."}
    print(json.dumps(plan, indent=2),flush=True)
    if not args.execute:
        return
    require(args.confirm_owned_targets and args.helper and args.helper_sha256 and re.fullmatch(r"[0-9a-f]{40}",args.source_commit or ""), "explicit owned-target confirmation, helper path/hash and source commit required")
    require(re.fullmatch(r"[0-9a-f]{64}",args.helper_sha256) and sha(args.helper)==args.helper_sha256, "helper binary identity differs")
    args.helper=args.helper.resolve()
    identity=json.loads(subprocess.run([str(args.helper),"identity"],check=True,capture_output=True,timeout=10,creationflags=subprocess.CREATE_NO_WINDOW).stdout)
    require(identity=={"commit":args.source_commit,"dirty":"false"},"helper embedded source identity is not the requested clean commit")
    if args.main_cf:
        args.main_cf=args.main_cf.resolve()
        require(args.main_cf.drive.upper()=="F:" and args.main_cf_sha256 and sha(args.main_cf)==args.main_cf_sha256 and args.main_cf.stat().st_size < 16*1024**2,"require exact small clean-room F fixture")
    if any(b!="file" for b in backends):
        require(sha(SEED)==SEED_SHA,"sealed SQL seed differs")
    if "mssql" in backends:
        require(sha(SQL_PROBE)==SQL_PROBE_SHA,"owned SQL helper differs")
    for backend in backends:
        reserve(backend)
    token=uuid.uuid4().hex
    root=LAB/("extension-lifecycle-oracle-"+token)
    root.mkdir()
    (root/".owned").write_text(MARKER+":"+token,encoding="utf8")
    write_json(root/"plan.json",plan)
    index=[]
    for backend in backends:
        for profile in profiles:
            for label in labels:
                case=Case(root,args,backend,profile,label)
                try:
                    case.initialize()
                    if label=="native-delete":
                        native_delete(case)
                    elif label=="native-shared-delete":
                        native_delete(case,shared_body=True)
                    elif label=="native-staged-delete":
                        native_stage_delete(case)
                    else:
                        unsigned(case,label.removeprefix("unsigned-"))
                except Exception as error:
                    case.manifest["failure"] = type(error).__name__ + ": " + str(error)
                    case.save()
                finally:
                    try:
                        case.cleanup()
                    except Exception as error:
                        case.manifest["cleanup_failure"] = type(error).__name__ + ": " + str(error)
                        case.save()
                    index.append({"case":case.run.name,"manifest_sha256":sha(case.run/"manifest.json"),"acceptance":case.manifest["acceptance"],"failure":case.manifest.get("failure"),"cleanup":case.manifest["cleanup"]})
                    write_json(root/"run-index.json",index)
    print(root,flush=True)

if __name__ == "__main__":
    main()
