"""Opt-in SQL Server lab for CovCombined. No existing database is accepted."""
import argparse
from contextlib import contextmanager, nullcontext
import ctypes
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import socket
import subprocess as sp
import sys
import tempfile
import time
import uuid
import xml.etree.ElementTree as ET

BUILDS = ("8.3.27.2214", "8.5.1.1150", "8.5.1.1529")
EXT = "--extension=CovCombined"
TABLES = ("Config", "ConfigSave", "ConfigCAS", "ConfigCASSave", "_ExtensionsInfo",
          "_ExtensionsInfoNGS", "_ExtensionsRestruct", "_ExtensionsRestructNGS")
GUID = r"([0-9a-fA-F-]{36})"


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def digest(path):
    return sha256(path.read_bytes()).hexdigest()


def inventory(root):
    return {p.relative_to(root).as_posix(): digest(p) for p in sorted(root.rglob("*"))
            if p.is_file() and p.name != "ConfigDumpInfo.xml"}


def fingerprint(files):
    return sha256(json.dumps(files, sort_keys=True).encode()).hexdigest()


def command(args, *, timeout=120, env=None):
    return sp.run(args, capture_output=True, timeout=timeout, env=env,
                  creationflags=sp.CREATE_NO_WINDOW)


def sql(query, db="master"):
    result = command(["sqlcmd", "-S", "localhost", "-E", "-C", "-b", "-l", "8", "-t", "45",
                      "-d", db, "-W", "-h", "-1", "-s", "|", "-Q", "SET NOCOUNT ON; " + query])
    require(result.returncode == 0, "sqlcmd failed")
    return result.stdout.decode("ascii").strip()


def snapshot(db):
    query = "SELECT " + ",".join(f"(SELECT COUNT_BIG(*) FROM dbo.[{t}])" for t in TABLES)
    return dict(zip(TABLES, map(int, sql(query, db).split("|")), strict=True))


def database_id(db):
    return sql("SELECT CONVERT(varchar(64), HASHBYTES('SHA2_256',"
               "CONVERT(binary(16), database_guid)),2) FROM sys.database_recovery_status "
               "WHERE database_id=DB_ID()", db)


@contextmanager
def database(row):
    db = "ibcmd1204_" + uuid.uuid4().hex
    # CREATE must succeed before the cleanup path is armed.
    sql(f"CREATE DATABASE [{db}] COLLATE Cyrillic_General_CI_AS")
    row["database_removed"] = False
    try:
        row["database_fingerprint"] = database_id(db)
        require(len(row["database_fingerprint"]) == 64, "missing database identity")
        yield db
    finally:
        current = database_id(db)
        require(current == row.get("database_fingerprint"), "database ownership changed")
        sql(f"DROP DATABASE [{db}]")
        row["database_removed"] = sql(f"SELECT COUNT(*) FROM sys.databases WHERE name='{db}'") == "0"
        require(row["database_removed"], "database still present")


def private_servers(bin_dir, root, port):
    # This subprocess owns one non-inheritable Windows Job handle. Closing the
    # last handle (including on parent pipe EOF) stops only this server tree.
    from ctypes import wintypes as w
    k = ctypes.WinDLL("kernel32", use_last_error=True)
    k.CreateJobObjectW.restype = w.HANDLE
    job = k.CreateJobObjectW(None, None)
    require(job, "job creation failed")
    class Limits(ctypes.Structure):
        _fields_ = [("process_time", ctypes.c_longlong), ("job_time", ctypes.c_longlong),
                    ("flags", w.DWORD), ("min_ws", ctypes.c_size_t), ("max_ws", ctypes.c_size_t),
                    ("active", w.DWORD), ("affinity", ctypes.c_size_t), ("priority", w.DWORD),
                    ("scheduling", w.DWORD), ("io", ctypes.c_ulonglong * 6),
                    ("memory", ctypes.c_size_t * 4)]
    limits = Limits(flags=0x2000)  # JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
    require(k.SetInformationJobObject(w.HANDLE(job), 9, ctypes.byref(limits), ctypes.sizeof(limits)),
            "job limits failed")
    require(k.AssignProcessToJobObject(w.HANDLE(job), w.HANDLE(-1)), "job assignment failed")
    agent = sp.Popen([bin_dir / "ragent.exe", "-agent", "-port", str(port),
                      "-regport", str(port+1), "-range", f"{port+10}:{port+39}",
                      "-d", root / "srvinfo"], stdin=sp.DEVNULL, creationflags=sp.CREATE_NO_WINDOW)
    ras = sp.Popen([bin_dir / "ras.exe", "cluster", f"--port={port+5}", f"localhost:{port}"],
                   stdin=sp.DEVNULL, creationflags=sp.CREATE_NO_WINDOW)
    (root / "anchors.json").write_text(json.dumps([agent.pid, ras.pid]))
    sys.stdin.buffer.read(1)  # Parent owns the pipe and closes it on every exit path.


def free_port_block():
    for _ in range(50):
        base = 10000 + (uuid.uuid4().int % 500) * 50
        try:
            for n in range(base, base+40):
                with socket.socket() as sock:
                    sock.bind(("", n))
            return base
        except OSError:
            continue
    raise ValueError("no free private port range")


def identifier(text, key):
    ids = re.findall(rf"(?m)^{key}\s*:\s*{GUID}\s*$", text)
    require(len(ids) == 1, f"expected one {key}")
    value = uuid.UUID(ids[0])
    require(value.int != 0, "nil identifier")
    return str(value)


@contextmanager
def cluster(bin_dir, build, work, db, row):
    files = [bin_dir / f"{tool}.exe" for tool in ("ragent", "ras", "rac")]
    require(all(p.is_file() for p in files), "exact server tools unavailable")
    for p in files:
        result = command(["pwsh", "-NoProfile", "-Command",
                          "(Get-Item -LiteralPath $env:COV_TOOL).VersionInfo.FileVersion"],
                         env={**os.environ, "COV_TOOL": str(p)})
        require(result.returncode == 0 and result.stdout.decode().strip() == build,
                "server build mismatch")
    port = free_port_block()
    endpoint = f"localhost:{port+5}"
    child = sp.Popen([sys.executable, "-B", __file__, "_servers", bin_dir, work, str(port)],
                     stdin=sp.PIPE, stdout=sp.DEVNULL, stderr=sp.DEVNULL,
                     creationflags=sp.CREATE_NO_WINDOW)

    def rac(*args):
        require(child.poll() is None, "private server launcher exited")
        result = command([files[2], endpoint, *args], timeout=45)
        require(result.returncode == 0, "rac " + " ".join(args[:2]) + " refused")
        return result.stdout.decode("utf-8", "replace")

    try:
        anchors = work / "anchors.json"
        for _ in range(100):
            if anchors.is_file() and anchors.stat().st_size:
                break
            require(child.poll() is None, "private cluster failed to start")
            time.sleep(0.1)
        agent, ras = json.loads(anchors.read_text())
        # Never submit a registration to a listener that won a port race.
        probe = """
        $ErrorActionPreference = 'Stop'
        $listeners = Get-NetTCPConnection -State Listen
        foreach ($pair in @(@($env:COV_AGENT, $env:COV_AGENT_PORT), @($env:COV_RAS, $env:COV_RAS_PORT))) {
            $owned = @($listeners | Where-Object LocalPort -eq ([int]$pair[1]))
            if (!$owned.Count) { exit 1 }
            if ($owned.OwningProcess | Where-Object { $_ -ne [int]$pair[0] }) { exit 2 }
            if ((Get-Process -Id $pair[0]).Parent.Id -ne [int]$env:COV_PARENT) { exit 2 }
        }
        """
        for _ in range(10):
            check = command(["pwsh", "-NoProfile", "-Command", probe], env={
                **os.environ, "COV_PARENT": str(child.pid), "COV_AGENT": str(agent),
                "COV_RAS": str(ras), "COV_AGENT_PORT": str(port), "COV_RAS_PORT": str(port+5)})
            if check.returncode == 0:
                break
            require(check.returncode == 1, "foreign private cluster listener")
            time.sleep(1)
        else:
            raise ValueError("private listeners unavailable")
        for _ in range(30):
            try:
                cluster_id = identifier(rac("cluster", "list"), "cluster")
                break
            except ValueError:
                time.sleep(1)
        else:
            raise ValueError("no private cluster")
        cid = f"--cluster={cluster_id}"
        require(not rac("infobase", "summary", "list", cid).strip(), "cluster is not empty")
        rac("infobase", "create", cid, f"--name={db}", "--dbms=MSSQLServer",
            "--db-server=localhost", f"--db-name={db}", "--locale=ru_RU",
            "--scheduled-jobs-deny=on")
        summary = rac("infobase", "summary", "list", cid)
        ib = identifier(summary, "infobase")
        require(re.search(rf"(?m)^name\s*:\s*{db}\s*$", summary), "registration mismatch")
        row["registered"] = True
        try:
            yield [f"--cluster-id={cluster_id}", f"--infobase-id={ib}",
                   f"--rac={files[2]}", f"--ras-endpoint={endpoint}"], port+1
        finally:
            rac("infobase", "drop", cid, f"--infobase={ib}")
            row["unregistered"] = not rac("infobase", "summary", "list", cid).strip()
            require(row["unregistered"], "private registration retained")
    finally:
        child.stdin.close()
        child.wait(timeout=20)
        time.sleep(1)


def identity(tree):
    config = ET.parse(tree / "Configuration.xml").getroot()[0]
    props = config.find("{*}Properties")
    require(props.findtext("{*}Name") == "CovCombined", "wrong extension")
    return str(uuid.UUID(config.attrib["uuid"])), props.findtext("{*}Version")


def check_inputs(root, build):
    before, after = root / "before", root / "after-input"
    initial, updated = identity(before), identity(after)
    require(initial[0] == updated[0] and (initial[1], updated[1]) == ("1.2.0.7", "1.2.0.8"),
            "unexpected extension identity or version transition")
    baseline, candidate = inventory(before), inventory(after)
    require(set(candidate) - set(baseline) == {"Catalogs/Cov_VerifiedAddition.xml",
                                              "InformationRegisters/Cov_VerifiedRegister.xml"},
            "unexpected additions")
    require({k for k in baseline if candidate.get(k) != baseline[k]} ==
            {"Configuration.xml", "Documents/Cov_ExistingDoc.xml"}, "unexpected edits")
    fields = ET.parse(after / "Documents/Cov_ExistingDoc.xml")
    require("RegressionTag" in [n.text for n in fields.findall(".//{*}Attribute/{*}Properties/{*}Name")],
            "new document field missing")
    fixture = (Path(__file__).resolve().parents[2] / "tests/fixtures/1c-fixtures/coverage" /
               build / "extensions/combined-real-world")
    require(inventory(fixture/"input/base") == inventory(root/"base") and
            inventory(fixture/"native/CovCombined") == baseline, "wrong pinned baseline")
    manifest = json.loads((fixture/"manifest.json").read_text(encoding="utf-8"))
    require(manifest["evidence"]["platform_version"] == build and
            manifest["variants"][0]["file"]["decoded_sha256"] == digest(root/"before.cfe"),
            "wrong pinned CFE")
    record, = (r for r in json.loads((root.parent / "manifest.json").read_text())["records"]
               if r["platform"] == build)
    require(record["after_input_sha256"] == candidate and
            record["before_cfe_sha256"] == digest(root / "before.cfe"), "input hash mismatch")
    return {"extension_id": initial[0], "before": initial[1], "after": updated[1],
            "base_sha256": fingerprint(inventory(root / "base")),
            "before_sha256": fingerprint(baseline), "after_sha256": fingerprint(candidate),
            "cfe_sha256": record["before_cfe_sha256"]}


def offline(exe, root, build, work):
    """Compare both supplied trees independently of SQL activation."""
    opts = ["--platform", build, "--base-source", root/"base"]
    sizes = {}
    for case in ("before", "after-input"):
        archive = root/"before.cfe"
        if case == "after-input":
            archive = work/"updated.cfe"
            built = command([exe, "--telemetry", "cf", "bootstrap", root/case, archive, *opts])
            require(built.returncode == 0, "offline update compilation failed")
        output = work/case
        export = command([exe, "--telemetry", "cf", "export", archive, output, *opts, "--fail-on-opaque"])
        require(export.returncode == 0, "offline CFE export failed")
        actual = inventory(output)
        require(actual == inventory(root/case), "offline CFE payload mismatch")
        sizes[case] = len(actual)
    return sizes


def reason(result):
    text = (result.stdout + result.stderr).decode("utf-8", "replace")
    # Keep paths, database names, server identities and raw SQL out of evidence.
    for fragment, label in [
        ('configuration extension "CovCombined" was not found', "extension_not_found"),
        ("extension writes require --cluster-id", "missing_cluster"),
        ("standard extension import/apply is evidenced only", "write_profile_not_admitted"),
        ("extension writes require an exact build", "write_profile_not_admitted"),
        ("UnknownIssuer", "tls_unknown_issuer"),
        ("named extension is not in the existing registry", "not_registered"),
        ("unmeasured exact extension staging build", "staging_profile_not_admitted"),
    ]:
        if fragment in text:
            return label
    # This probe supplies exactly eight bytes of the archive header. A
    # registry or connection refusal does not prove the parser saw it.
    if re.search(r"stream range is out of bounds: address 0, length 16, stream length 8\b", text):
        return "truncated_input"
    return "unclassified_refusal"


def retained_state(initial, final):
    require(initial == final, "state changed on refusal")
    require(initial["Config"] > 0 and not any(initial[t] for t in TABLES[1:]),
            "not a clean main-only database")


def observe(db, run, step, data_sha256=None):
    """Independent observations on the isolated target, not a locked write preimage."""
    counts = snapshot(db)
    # Hash the ordered main records inside SQL. Never return a row or payload.
    config = sql("SELECT CONVERT(varchar(64), HASHBYTES('SHA2_256', (SELECT FileName, PartNo, "
                 "Creation, Modified, Attributes, DataSize, CONVERT(varbinary(max),BinaryData) AS payload "
                 "FROM dbo.Config ORDER BY FileName, PartNo FOR JSON PATH, INCLUDE_NULL_VALUES)), 2)", db)
    require(re.fullmatch("[A-F0-9]{64}", config), "missing main configuration fingerprint")
    result = run(step+"_generation", "config", "generation-id", allow_failure=True)
    value = result.stdout.strip()
    generation = None
    if not result.returncode and re.fullmatch(b"[0-9a-fA-F]{40}", value) and int(value, 16):
        generation = sha256(value.lower()).hexdigest()
    return dict(counts=counts, config_sha256=config.lower(), generation_sha256=generation,
                data_sha256=data_sha256)


def verify_refusal(before, after):
    retained_state(before["counts"], after["counts"])
    require(before["config_sha256"] and before == after, "main state changed on refusal")


def install_evidence(row):
    """Distinguish failure at import from failure after a successful import."""
    phases = row.get("phases", {})
    first, staged, last = (phases.get(k) for k in ("before_import", "after_import", "after_apply"))
    result = dict(status="unconfirmed", generation_scope="main", generation_changed=None,
                  extension_generation="unconfirmed", fresh_session=bool(row.get("fresh_session")))
    if not first or not staged:
        return result
    start, end = first.get("generation_sha256"), (last or staged).get("generation_sha256")
    if start and end:
        result["generation_changed"] = start != end
    action = "import" if row["route"] == "xml" else "load"
    commands = [(c["step"], c["exit"]) for c in row["commands"] if c["step"] in (action, "first_apply")]
    if len(commands) == 1 and commands[0][0] == action and commands[0][1] and not last:
        verify_refusal(first, staged)
        result["status"] = "refused_before_apply"
    elif last and len(commands) == 2 and commands[0] == (action, 0) and commands[1][0] == "first_apply":
        if commands[1][1]:
            verify_refusal(first, last)
            result["status"] = "refused_at_apply"
        elif (result["fresh_session"] and result["generation_changed"] is not None
              and (row.get("build") != "8.3.27.2214" or row.get("main_control") == "verified")
              and first["counts"]["_ExtensionsInfo"] == 0 and last["counts"]["_ExtensionsInfo"] == 1
              and row.get("installed", {}).get("version") == "1.2.0.7"
              and row["installed"]["sha256"] == row["inputs"]["before_sha256"]):
            result["status"] = "verified"
    return result


def session(phase, port, db, build):
    script = Path(__file__).with_name("covcombined_session.ps1")
    result = command(["powershell.exe", "-NoProfile", "-NonInteractive", "-File", script,
                      "-Database", db, "-Port", str(port), "-Phase", phase, "-Build", build])
    require(result.returncode == 0, "fresh COM session failed")
    ids = json.loads(result.stdout)
    expected = {"main"} if phase in ("seed_main", "verify_main") else (
        {"catalog", "document"} if phase == "seed" else {"catalog", "document", "addition"})
    require(ids.keys() == expected and all(uuid.UUID(v).int for v in ids.values()),
            "missing data identifiers")
    return ids


def verify_info(output, version):
    # Read only the public name, version and activity from render_native_registry.
    fields = [line.partition(b":") for line in output.splitlines()]
    for key, expected in ((b"name", b'"CovCombined"'), (b"version", f'"{version}"'.encode()),
                          (b"active", b"yes")):
        values = [value.strip() for label, _, value in fields if label.strip() == key]
        require(values == [expected], "extension info mismatch: " + key.decode())


def active_state(run, work, db, row, phase, expected):
    info = run(phase+"_info", "config", "extension", "info", "--name=CovCombined")
    expected_identity = identity(expected)
    verify_info(info.stdout, expected_identity[1])
    counts = snapshot(db)
    require(counts["_ExtensionsInfo"] == 1 and counts["ConfigCAS"] > 0 and
            not any(counts[t] for t in TABLES if t not in ("Config", "ConfigCAS", "_ExtensionsInfo")),
            "unsettled extension state")
    registry = sql("SELECT CONVERT(varchar(32),_IDRRef,2),"
                   "CONVERT(varchar(64),HASHBYTES('SHA2_256',_ExtensionZippedInfo),2) "
                   "FROM dbo._ExtensionsInfo WHERE _ExtName=N'CovCombined'", db)
    require(re.fullmatch(r"[A-F0-9]{32}\|[A-F0-9]{64}", registry), "registry identity")
    output = work / phase
    run(phase+"_export", "config", "export", EXT, output)
    require(identity(output) == expected_identity, "exported identity/version mismatch")
    files = inventory(output)
    row[phase] = {"counts": counts, "registry_sha256": sha256(registry.encode()).hexdigest(), "files": len(files),
                  "active": True, "version": expected_identity[1], "sha256": fingerprint(files)}
    require(files == inventory(expected), "exported tree differs")
    return registry


def lifecycle(run, root, work, flags, row, port, db):
    before = active_state(run, work, db, row, "installed", root/"before")
    row["step"] = "seed"
    old = session("seed", port, db, row["build"])
    row["seed_sha256"] = fingerprint(old)
    row["fresh_session"] = True
    row["install_evidence"] = install_evidence(row)
    require(row["install_evidence"]["status"] == "verified", "first installation unconfirmed")
    row["update"] = "started"
    run("update_import", "config", "import", EXT, *flags, root/"after-input")
    run("update_apply", "config", "apply", EXT, *flags, "--force", "--dynamic=disable")
    after = active_state(run, work, db, row, "updated", root/"after-input")
    require(before.split("|")[0] == after.split("|")[0] and before != after,
            "registration replaced or version unchanged")
    row["step"] = "data_update"
    new = session("update", port, db, row["build"])
    require(old.items() <= new.items(), "old reference changed")
    row["data_sha256"] = fingerprint(new)
    row["update"] = "passed"
    row["repeat"] = "started"
    run("repeat_apply", "config", "apply", EXT, *flags, "--force", "--dynamic=disable")
    repeated = active_state(run, work, db, row, "repeated", root/"after-input")
    require(repeated == after and row["updated"] == row["repeated"], "repeat changed storage")
    row["step"] = "data_verify"
    require(session("verify", port, db, row["build"]) == new, "repeat changed application data")
    row["repeat"] = "passed"


def attempt(exe, build, root, route, work, bin_dir, row):
    with database(row) as db:
        common = ["--dbms=MSSQLServer", "--db-server=localhost", "--db-name="+db, "--platform="+build]
        env = {**os.environ, "IBCMD_RS_DB_TRUST_CERT": "true", "TEMP": str(work), "TMP": str(work)}

        def run(step, *args, allow_failure=False):
            row["step"] = step
            result = command([exe, "--telemetry", "infobase", *args, *common], env=env, timeout=300)
            info = {"step": step, "exit": result.returncode}
            row["commands"].append(info)
            if result.returncode:
                info["reason"] = reason(result)
                if not allow_failure:
                    raise ValueError(info["reason"])
            return result

        receipt = work / "create.json"
        run("main", "create", "--locale=ru_RU", "--import="+str(root/"base"),
            "--apply", "--force", "--report="+str(receipt))
        created = json.loads(receipt.read_text(encoding="utf-8-sig"))
        require(created["ok"] and created["apply"]["executed"] and
                created["apply"]["platform_profile"] == "platform-"+build, "wrong main profile")
        row["profile"] = created["apply"]["platform_profile"]
        main = work / "main"
        run("main_export", "config", "export", main)
        expected = ET.parse(root/"base/Configuration.xml").getroot()[0]
        actual = ET.parse(main/"Configuration.xml").getroot()[0]
        require(expected.attrib["uuid"] == actual.attrib["uuid"] and
                expected.findtext("{*}Properties/{*}CompatibilityMode") ==
                actual.findtext("{*}Properties/{*}CompatibilityMode"), "wrong main identity")
        row["main_sha256"] = fingerprint(inventory(main))
        listed = run("empty_list", "config", "extension", "list")
        require(b"CovCombined" not in listed.stdout + listed.stderr, "already installed")
        row["step"] = "cluster"
        available = all((bin_dir / f"{tool}.exe").is_file() for tool in ("ragent", "ras", "rac"))
        row["server_tools"] = available
        # A local named CFE load can be refused before a cluster is needed.
        # Missing tools can never satisfy first-install acceptance.
        servers = cluster(bin_dir, build, work, db, row) if available else nullcontext(([], None))
        with servers as (flags, port):
            row["main_control"] = "unconfirmed"
            control = None
            if port and build == "8.3.27.2214":
                try:
                    control = fingerprint(session("seed_main", port, db, build))
                    row["main_control"] = "seeded"
                except (ValueError, OSError, sp.SubprocessError):
                    # Keep collecting negative controls without claiming a COM readback.
                    row["main_control"] = "seed_failed"

            def verify_control(observation):
                if control:
                    row["main_control"] = "verify_failed"
                    current = fingerprint(session("verify_main", port, db, build))
                    observation["data_sha256"] = current
                    require(current == control, "main control changed")
                    row["main_control"] = "verified"

            initial = row["initial_state"] = observe(db, run, "initial", control)
            row["initial"] = initial["counts"]
            retained_state(row["initial"], row["initial"])
            # Exercise a separate invalid input even if registration becomes supported.
            bad = work/"truncated.cfe"
            bad.write_bytes((root/"before.cfe").read_bytes()[:8])
            row["truncated_control"] = "unconfirmed"
            refused = run("truncated", "config", "load", EXT, bad, allow_failure=True)
            require(refused.returncode != 0, "truncated archive accepted")
            checked = row["after_truncated_state"] = observe(db, run, "after_truncated")
            row["after_truncated"] = checked["counts"]
            verify_control(checked)
            verify_refusal(initial, checked)
            if reason(refused) == "truncated_input":
                row["truncated_control"] = "confirmed"

            phases = row["phases"] = {}
            before = phases["before_import"] = observe(db, run, "before_import", checked["data_sha256"])
            verify_refusal(initial, before)
            if route == "xml":
                result = run("import", "config", "import", EXT, *flags, root/"before", allow_failure=True)
            else:
                result = run("load", "config", "load", EXT, root/"before.cfe", allow_failure=True)
            # Record staging as observed, without assuming a particular pending layout.
            final = phases["after_import"] = observe(db, run, "after_import")
            if not result.returncode:
                require(port is not None, "no matching cluster for apply")
                result = run("first_apply", "config", "apply", EXT, *flags, "--force",
                             "--dynamic=disable", allow_failure=True)
                final = phases["after_apply"] = observe(db, run, "after_apply")
            row["final"] = final["counts"]
            if result.returncode:
                row["refusal"] = reason(result)
            # Preserve the SQL evidence even if the new client session fails.
            verify_control(final)
            row["install_evidence"] = install_evidence(row)
            if result.returncode:
                again = run("empty_list_after_refusal", "config", "extension", "list")
                require(again.stdout == listed.stdout, "extension list changed on refusal")
                row["status"] = "refused" if available else "blocked"
                return
            lifecycle(run, root, work, flags, row, port, db)
            row["status"] = "passed"


def run_passed(row):
    return (row["status"] == "passed" and row.get("truncated_control") == "confirmed"
            and row.get("database_removed") and row.get("scratch_removed") and row.get("unregistered"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", required=True, type=Path)
    parser.add_argument("--inputs", required=True, type=Path)
    parser.add_argument("--platform-root", type=Path, default=Path("C:/Program Files/1cv8"))
    parser.add_argument("--report", required=True, type=Path)
    parser.add_argument("--live-local-sql", action="store_true", required=True)
    args = parser.parse_args()
    require(sys.platform == "win32", "Windows lab required")
    exe = args.exe.resolve(strict=True)
    version = command([exe, "--telemetry", "--version"])
    require(version.returncode == 0 and version.stdout.startswith(b"ibcmd-rs "), "wrong tool")
    report = {"binary_sha256": digest(exe), "version": version.stdout.decode().strip(), "runs": [], "sql_version":
              sql("SELECT CONVERT(varchar(40), SERVERPROPERTY('ProductVersion'))")}
    with args.report.open("x", encoding="utf-8") as output:
        for build in BUILDS:
            root = args.inputs.resolve()/build
            for route in ("xml", "cfe"):
                row = {"build": build, "route": route, "status": "blocked", "step": "input",
                       "commands": [], "update": "not_run", "repeat": "not_run"}
                row["install_evidence"] = install_evidence(row)
                report["runs"].append(row)
                temp = None
                try:
                    row["inputs"] = check_inputs(root, build)
                    with tempfile.TemporaryDirectory(prefix="cov1204-") as temp:
                        row["offline_files"] = offline(exe, root, build, Path(temp))
                        row["step"] = "database"
                        attempt(exe, build, root, route, Path(temp), args.platform_root/build/"bin", row)
                except Exception as error:
                    row["status"] = "blocked"
                    row["reason"] = str(error) if type(error) is ValueError else type(error).__name__
                    print(build, route, row["reason"], file=sys.stderr)
                if temp:
                    row["scratch_removed"] = not Path(temp).exists()
                print(build, route, row["status"], row.get("refusal", row.get("reason", "")), flush=True)
                if row.get("database_removed") is False:
                    break
            if row.get("database_removed") is False:
                break
        report["ok"] = (len(report["runs"]) == 6 and digest(exe) == report["binary_sha256"]
                        and all(run_passed(r) for r in report["runs"]))
        json.dump(report, output, ensure_ascii=False, indent=2)
    return 0 if report["ok"] else 1


if __name__ == "__main__":
    if sys.argv[1:2] == ["_servers"]:
        private_servers(Path(sys.argv[2]), Path(sys.argv[3]), int(sys.argv[4]))
    else:
        sys.exit(main())
