"""Opt-in #1487 database acceptance on the public property pilot."""
import argparse
from collections import Counter
from contextlib import contextmanager
from dataclasses import asdict
from hashlib import sha256
import io
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import tarfile
import unicodedata
import xml.etree.ElementTree as ET
from uuid import UUID, uuid4

from db_acceptance_adapters import FileCommandError
import property_pilot as pilot
from fixture_paths import ROOT, SUBMODULE, check_identity, git

ENGINES = ("File", "MSSQL", "PostgreSQL")
DUMP_INFO = "ConfigDumpInfo.xml"
EXTENSION = "CovCombined"


def require(condition, reason):
    if not condition:
        raise ValueError(reason)


def cases():
    """Use the pilot's actual operations and inputs, keeping historical CF counts separate."""
    for case in pilot.cases():
        if case.operation == "new_file" and case.new is not None:
            yield case
        if case.operation == "partial_file":
            yield case
    for case in pilot.catalog_presence():
        if case.operation in ("full_file", "partial_file"):
            yield case
    for server in ("true", "false"):
        for old, new in (("true", "false"), ("false", "true")):
            yield pilot.Case("full_file", pilot.CLIENT, old, new, server)
    yield pilot.COMMENT
    # Keep the original replay indices, including the comment control.
    for case in pilot.cases():
        if case.operation == "full_file" and case.field == pilot.CLIENT and case.new is None:
            yield case


def fixture_revision(corpus_repo):
    entry = git(ROOT, "ls-tree", "HEAD", "--", SUBMODULE).split()
    require(len(entry) == 4 and entry[:2] == ["160000", "commit"] and entry[3] == SUBMODULE,
            "missing fixture gitlink")
    revision = entry[2]
    require(git(ROOT, "ls-files", "--stage", "--", SUBMODULE).split() ==
            ["160000", revision, "0", SUBMODULE], "staged fixture gitlink differs from HEAD")
    if corpus_repo is None:
        corpus_repo = check_identity(ROOT)
    actual = git(corpus_repo, "--no-replace-objects", "rev-parse", "--verify", revision + "^{commit}")
    require(actual == revision, "pinned corpus commit unavailable")
    return revision


def source_identity(revision, corpus_repo, require_clean):
    """A replay can use an archive. A complete candidate must have two clean checkouts."""
    require(git(ROOT, "rev-parse", "HEAD") == revision, "different B6 revision")
    pin = fixture_revision(corpus_repo)
    identity = dict(revision=revision, gitlink_head=pin, gitlink_index=pin)
    if require_clean:
        corpus = corpus_repo or ROOT / SUBMODULE
        head = git(corpus, "rev-parse", "HEAD")
        require(head == pin, "checked out fixture revision differs from the gitlink")
        for tree in (ROOT, corpus):
            require(not git(tree, "status", "--porcelain=v1", "--untracked-files=all",
                            "--ignore-submodules=none"), "B6 requires clean project and corpus checkouts")
        identity.update(corpus_head=head, clean=True)
    return identity


def case_archive(repo, revision, build, destination, case):
    """Materialize only the pinned paths needed by this case, without a checkout."""
    prefix = f"coverage/{build}/"
    if case is None:
        prefix += "extensions/combined-real-world/"
        paths = ["manifest.json", "input/base", "native/" + EXTENSION]
    else:
        prefix += "combined/native/"
        paths = ["Configuration.xml", "Languages",
                 pilot.ZERO if case.path == pilot.ZERO else pilot.CATALOG, pilot.MODULE]
    blob = subprocess.check_output(
        ["git", "-C", str(repo), "--no-replace-objects", "archive", "--format=tar", revision,
         "--", *(prefix + name for name in paths)], stderr=subprocess.PIPE,
        env=dict(os.environ, GIT_NO_LAZY_FETCH="1"), timeout=60)
    with tarfile.open(fileobj=io.BytesIO(blob), mode="r:") as archive:
        for member in archive:
            if member.isdir():
                continue
            require(member.isfile() and member.name.startswith(prefix), "unexpected corpus entry")
            name = member.name[len(prefix):]
            require(any(name == p or name.startswith(p + "/") for p in paths)
                    and "\\" not in name and ":" not in name
                    and not {"", ".", ".."}.intersection(name.split("/")), "unsafe corpus path")
            path = destination / name
            require(path.resolve().is_relative_to(destination), "corpus path outside scratch")
            path.parent.mkdir(parents=True, exist_ok=True)
            with archive.extractfile(member) as source, path.open("xb") as output:
                shutil.copyfileobj(source, output)
    return destination


def prepare(work, case, native):
    source, edited = work / "source", work / "edited"
    pilot.small_tree(native, source, case.path == pilot.ZERO)
    if case.server == "false":
        pilot.change(source / pilot.MODULE, "Server", case.server)
    if case.old is not None and case != pilot.COMMENT:
        pilot.change(source / case.path, case.field, case.old)
    original = pilot.read(source, case)
    if case.old is not None:
        require(original["value"] == case.old, "wrong prior value")
    shutil.copytree(source, edited)
    pilot.edit(edited, case)
    pilot.compare_reference(case, pilot.read(edited, case),
                            dict(uuid=original["uuid"], present=case.new is not None, value=case.new))
    return source, edited, str(UUID(original["uuid"]))


def inventory(tree):
    return {file.relative_to(tree).as_posix(): pilot.digest(file)
            for file in tree.rglob("*") if file.is_file()}


def fingerprint(data):
    return sha256(json.dumps(data, sort_keys=True).encode()).hexdigest()


def compare(expected, actual):
    left, right = dict(expected), dict(actual)
    info = [side.pop(DUMP_INFO, None) for side in (left, right)]
    require("Configuration.xml" in left, "missing reference root")
    missing = left.keys() - right.keys()
    extra = right.keys() - left.keys()
    changed = {f for f in left.keys() & right.keys() if left[f] != right[f]}
    first = min(missing | changed | extra, default=None)
    return dict(missing=len(missing), changed=len(changed), extra=len(extra),
                first=first, expected=left.get(first), actual=right.get(first),
                config_dump_info=info, reference_sha256=fingerprint(left),
                observed_sha256=fingerprint(right))


def snapshot(db, row, label):
    state = dict(db.snapshot())
    for key in ("marker", "active", "staged"):
        require(isinstance(state.get(key), str) and state[key], f"missing {key} fingerprint")
    row["states"][label] = fingerprint(state)
    row.setdefault("configuration", {})[label] = {
        "active": state["active"], "staged": state["staged"]
    }
    marker = fingerprint(state["marker"])
    require(row.setdefault("marker_sha256", marker) == marker, "unrelated marker changed")
    return state


def verify_tree(row, label, expected, output):
    delta = compare(expected, inventory(output))
    row["exports"][label] = delta
    require(delta["first"] is None, f"{label} differs at {delta['first']}")


def readback(db, work, row, label, expected, state, *, staged=False):
    destination = work / label
    try:
        db.export(destination, staged=staged)
    finally:
        require(snapshot(db, row, "after_" + label) == state, f"{label} export changed stored data")
    verify_tree(row, label, expected, destination)


@contextmanager
def checked_write(db, row, operation, before):
    try:
        yield
    except Exception:
        # Even an unsupported write must leave the active and pending data intact.
        require(snapshot(db, row, "failed_" + operation) == before,
                f"failed {operation} changed stored data")
        raise


def transition(db, work, row, case, source, edited):
    creating = case.operation == "new_file"
    row["database_operation"] = "full_file" if case == pilot.COMMENT else case.operation
    initial = edited if creating else source
    before, expected = inventory(initial), inventory(edited)
    row.update(input_sha256=fingerprint(expected), initial_sha256=fingerprint(before))
    db.create(initial)
    baseline = snapshot(db, row, "created")
    readback(db, work, row, "initial", before, baseline)
    if creating:
        return
    partial = case.path if case.operation == "partial_file" else None
    invalid = case.new in (None, "")
    request = edited
    if partial and not invalid:
        # A full replacement instead of selection must be observable.
        request = work / "selection"
        shutil.copytree(edited, request)
        if partial == pilot.MODULE:
            pilot.edit(request, pilot.COMMENT)
        else:
            other = pilot.Case("partial_file", pilot.CLIENT, "true", "false")
            pilot.change(request / pilot.MODULE, pilot.CLIENT,
                         "true" if pilot.read(request, other)["value"] == "false" else "false")
    row["request_sha256"] = fingerprint(inventory(request))
    with checked_write(db, row, "stage", baseline):
        code = (db.stage(request, partial=partial, expected_field=case.field) if invalid
                else db.stage(request, partial=partial))
    if invalid:
        row["refusal"] = code
        after = snapshot(db, row, "refused")
        require(after == baseline, "refusal changed stored data or pending rows")
        readback(db, work, row, "after_refusal", before, after)
        require(code == "invalid_input", "expected a diagnosed invalid input")
        return
    require(code is None, f"unexpected refusal: {code}")
    pending = snapshot(db, row, "pending")
    require(pending["active"] == baseline["active"], "stage published early")
    require(pending["staged"] != baseline["staged"], "missing staged change")
    readback(db, work, row, "staged", expected, pending, staged=True)
    with checked_write(db, row, "apply", pending):
        db.apply()
    active = snapshot(db, row, "applied")
    require(active["active"] != baseline["active"], "no active change")
    require(active["staged"] == baseline["staged"], "pending change after apply")
    readback(db, work, row, "active", expected, active)
    with checked_write(db, row, "repeat", active):
        code = db.stage(request, partial=partial)
        require(code in (None, "no_changes"), f"unexpected repeat refusal: {code}")
        if code is None:
            db.apply()
    repeated = snapshot(db, row, "repeated")
    require(repeated == active, "unchanged repeat modified the database")
    readback(db, work, row, "repeat", expected, repeated)


def base_digest(tree):
    # Match input_tree_digest in the fixture generator extension_restructure_set.py.
    digest = sha256()
    for name, data in sorted((unicodedata.normalize("NFC", path.relative_to(tree).as_posix()),
                              path.read_bytes()) for path in tree.rglob("*") if path.is_file()):
        digest.update(name.encode("utf-8") + b"\0" + data)
    return digest.hexdigest()


def extension_inputs(fixture, build):
    base, source = fixture / "input/base", fixture / "native" / EXTENSION
    manifest = json.loads((fixture / "manifest.json").read_bytes())
    evidence = manifest["evidence"]
    variant, = (item for item in manifest["variants"] if item["name"] == EXTENSION)
    require(evidence["platform_version"] == build
            and evidence["status"] == variant["status"] == "platform_proven",
            "unverified extension profile")
    require(base_digest(base) == manifest["proven_inputs_sha256"]["input/base"],
            "extension base digest mismatch")
    files = variant["files"]
    expected = {item["path"].removeprefix(EXTENSION + "/"): item["sha256"] for item in files
                if item["path"].startswith(EXTENSION + "/")}
    require(len(expected) == len(files) and inventory(source) == expected,
            "extension file inventory mismatch")

    def witness(tree, name, adopted=False):
        path = f"Catalogs/{name}.xml"
        obj, = ET.fromstring((tree / path).read_bytes())
        require(obj.tag.rsplit("}", 1)[-1] == "Catalog", "expected catalog witness")
        props, = obj.findall("{*}Properties")
        roles = [tag.text for tag in props.findall("{*}ObjectBelonging")]
        links = props.findall("{*}ExtendedConfigurationObject")
        require(roles == (["Adopted"] if adopted else []) and len(links) == int(adopted),
                f"unexpected catalog ownership for {name}")
        lengths = props.findall("{*}CodeLength")
        require(len(lengths) == 1 and lengths[0].text == "9" and not len(lengths[0]),
                f"unexpected CodeLength for {name}")
        return dict(path=path, uuid=str(UUID(obj.attrib["uuid"])), code_length=9,
                    base_uuid=str(UUID(links[0].text or "")) if adopted else None)

    original = witness(base, "CovBase")
    borrowed = witness(source, "CovBase", adopted=True)
    own = witness(source, "Cov_Own")
    require(borrowed["base_uuid"] == original["uuid"], "extension refers to a different base catalog")
    return {"Adopted": borrowed, "Own": own}


def extension(db, fixture, work, row):
    base, source = work / "base", work / "extension"
    shutil.copytree(fixture / "input/base", base)
    shutil.copytree(fixture / "native" / EXTENSION, source)
    before, expected = inventory(base), inventory(source)
    db.create(base, catalog_uuid=row["objects"]["Adopted"]["base_uuid"])
    baseline = snapshot(db, row, "created")
    readback(db, work, row, "initial", before, baseline)
    destination = work / "extension-result"
    db.extension(source, destination)
    extended = snapshot(db, row, "extended")
    verify_tree(row, "extension", expected, destination)
    readback(db, work, row, "base-result", before, extended)


def free_space(parent):
    drives = {parent.anchor: 0}
    if os.name == "nt":
        drives.update({f"{letter}:\\": limit for letter, limit in (("C", 10), ("D", 10), ("F", 100))
                       if Path(f"{letter}:\\").exists()})
    return {path: shutil.disk_usage(path).free for path in drives}, drives


def windows_owner_sid(path=None):
    """TokenOwner for this process or the owner of a file, copied before releasing its buffer."""
    import ctypes as ct
    from ctypes import wintypes as w

    kernel = ct.WinDLL("kernel32", use_last_error=True)
    advapi = ct.WinDLL("advapi32", use_last_error=True)
    ptr = ct.POINTER(ct.c_void_p)
    advapi.GetLengthSid.argtypes = (ct.c_void_p,)
    advapi.GetLengthSid.restype = w.DWORD

    def copy_sid(sid):
        require(bool(sid), "missing owner SID")
        return ct.string_at(sid, advapi.GetLengthSid(sid))

    if path is None:
        kernel.GetCurrentProcess.restype = w.HANDLE
        advapi.OpenProcessToken.argtypes = (w.HANDLE, w.DWORD, ct.POINTER(w.HANDLE))
        advapi.GetTokenInformation.argtypes = (w.HANDLE, ct.c_int, ct.c_void_p,
                                               w.DWORD, ct.POINTER(w.DWORD))
        kernel.CloseHandle.argtypes = (w.HANDLE,)
        token = w.HANDLE()
        if not advapi.OpenProcessToken(kernel.GetCurrentProcess(), 0x0008, ct.byref(token)):
            raise ct.WinError(ct.get_last_error())
        try:
            size = w.DWORD()
            # TokenOwner = 4. The returned TOKEN_OWNER starts with a PSID.
            advapi.GetTokenInformation(token, 4, None, 0, ct.byref(size))
            if not size.value:
                raise ct.WinError(ct.get_last_error())
            buffer = ct.create_string_buffer(size.value)
            if not advapi.GetTokenInformation(token, 4, buffer, size, ct.byref(size)):
                raise ct.WinError(ct.get_last_error())
            return copy_sid(ct.c_void_p.from_buffer(buffer))
        finally:
            kernel.CloseHandle(token)

    owner, descriptor = ct.c_void_p(), ct.c_void_p()
    get_security = advapi.GetNamedSecurityInfoW
    get_security.argtypes = (w.LPCWSTR, ct.c_int, w.DWORD, ptr, ptr, ptr, ptr, ptr)
    get_security.restype = w.DWORD
    kernel.LocalFree.argtypes = (ct.c_void_p,)
    kernel.LocalFree.restype = ct.c_void_p
    # SE_FILE_OBJECT, OWNER_SECURITY_INFORMATION
    error = get_security(str(path), 1, 1, ct.byref(owner), None, None, None, ct.byref(descriptor))
    if error:
        raise ct.WinError(error)
    try:
        return copy_sid(owner)
    finally:
        kernel.LocalFree(descriptor)


def windows_check_idle(work):
    # The unique directory name also catches relative paths and alternate
    # separators. Keep command lines inside CIM's process, out of the report.
    script = r"""
$ErrorActionPreference = 'Stop'
$driver = [int]$env:IBCMD_CHECK_PID
$needle = $env:IBCMD_CHECK_DIRECTORY
$seen = $false
foreach ($p in Get-CimInstance Win32_Process -Property ProcessId,ParentProcessId,ExecutablePath,CommandLine) {
    if ($p.ProcessId -eq $PID) { continue }
    if ($p.ProcessId -eq $driver) {
        if (!$p.ExecutablePath -or !$p.CommandLine) { exit 2 }
        $seen = $true
        continue
    }
    if ($p.ParentProcessId -eq $driver) { exit 3 }
    foreach ($value in $p.ExecutablePath, $p.CommandLine) {
        if ($value -and $value.IndexOf($needle, [StringComparison]::OrdinalIgnoreCase) -ge 0) {
            exit 4
        }
    }
}
if (!$seen) { exit 2 }
Write-Output 'idle'
"""
    system = Path(os.environ["SystemRoot"])
    shell = system / "System32/WindowsPowerShell/v1.0/powershell.exe"
    result = subprocess.run(
        [shell, "-NoProfile", "-NonInteractive", "-Command", script],
        env=dict(SystemRoot=str(system), WINDIR=str(system), PATH=str(system / "System32"),
                 IBCMD_CHECK_PID=str(os.getpid()), IBCMD_CHECK_DIRECTORY=work.name),
        stdin=subprocess.DEVNULL, capture_output=True, timeout=30,
        creationflags=subprocess.CREATE_NO_WINDOW,
    )
    require(result.returncode == 0 and result.stdout.strip() == b"idle",
            f"cannot establish idle Windows workspace (CIM exit {result.returncode})")


def check_idle(work, psutil):
    owner = psutil.Process().username()
    for proc in psutil.process_iter(["pid", "username"]):
        if proc.pid == os.getpid() or proc.info["username"] != owner:
            continue
        try:
            # The launcher can mention the scratch path while waiting for us.
            # Its working directory and open handles still count.
            if proc.pid != os.getppid():
                require(not any(str(work).casefold() in a.casefold() for a in proc.cmdline()),
                        "process in work")
            require(not Path(proc.cwd()).is_relative_to(work), "active work directory")
            if os.name != "nt":
                require(not any(Path(f.path).is_relative_to(work) for f in proc.open_files()),
                        "file in use")
        except psutil.NoSuchProcess:
            continue


def exclusive(path):
    if os.name == "nt":
        import ctypes
        from ctypes import wintypes
        kernel = ctypes.WinDLL("kernel32", use_last_error=True)
        create = kernel.CreateFileW
        create.argtypes = (wintypes.LPCWSTR, wintypes.DWORD, wintypes.DWORD,
                           wintypes.LPVOID, wintypes.DWORD, wintypes.DWORD, wintypes.HANDLE)
        create.restype = wintypes.HANDLE
        handle = create(str(path), 0x80000000, 0, None, 3, 0x02200000, None)
        if handle == wintypes.HANDLE(-1).value:
            raise ctypes.WinError(ctypes.get_last_error())
        kernel.CloseHandle(wintypes.HANDLE(handle))
    else:
        import fcntl
        with path.open("rb") as stream:
            fcntl.flock(stream, fcntl.LOCK_EX | fcntl.LOCK_NB)


def remove_work(work, identity, ledger, psutil):
    require(work.resolve(strict=True) == work and os.path.samestat(identity, work.lstat()),
            "work identity changed")
    expected = windows_owner_sid() if os.name == "nt" else os.geteuid()

    def verify_owner(path):
        actual = windows_owner_sid(path) if os.name == "nt" else path.lstat().st_uid
        require(actual == expected, "unexpected file owner")

    verify_owner(work)
    files, directories = [], [work]
    ledger["bytes"] = 0
    for directory in directories:
        for path in directory.iterdir():
            info = path.lstat()
            require(not path.is_symlink() and not getattr(info, "st_file_attributes", 0)
                    & stat.FILE_ATTRIBUTE_REPARSE_POINT, "link in work")
            verify_owner(path)
            require(path.suffix.lower() not in (".mdf", ".ldf", ".ndf"),
                    "database files must be removed by the SQL server")
            if stat.S_ISDIR(info.st_mode):
                directories.append(path)
            else:
                require(stat.S_ISREG(info.st_mode) and info.st_nlink == 1, "unexpected scratch entry")
                files.append(path)
                ledger["bytes"] += info.st_size
    if os.name == "nt":
        windows_check_idle(work)
    else:
        check_idle(work, psutil)
    for path in files:
        exclusive(path)
    if os.name == "nt":
        for directory in directories:
            exclusive(directory)
    require(work.resolve(strict=True) == work and os.path.samestat(identity, work.lstat()),
            "work identity changed before removal")
    for path in files:
        path.unlink()
    for path in reversed(directories):
        path.rmdir()
    require(not os.path.lexists(work), "work still present")


@contextmanager
def workspace(parent, token, ledger, peak):
    psutil = None
    if os.name != "nt":
        import psutil

    work = parent / f"db-acceptance-{token}"
    before, limits = free_space(parent)
    ledger.update(path=str(work), before=before, status="not_created", bytes=None)
    require(all(before[d] >= (n + peak) * 2**30 for d, n in limits.items()),
            "insufficient disk reserve")
    work.mkdir(mode=0o700)
    ledger["status"] = "blocked"
    identity = work.lstat()
    try:
        yield work
    finally:
        try:
            require(not ledger.get("sql_pending"), "SQL cleanup unverified")
            remove_work(work, identity, ledger, psutil)
            ledger["status"] = "removed"
        except Exception as exc:
            # Validation errors here contain only our own invariant names.
            ledger["error"] = str(exc) if type(exc) is ValueError else type(exc).__name__
        finally:
            try:
                ledger["after"] = free_space(parent)[0]
            except OSError:
                ledger["status"] = "unverified"
                raise


def measure(engine, build, case, args, open_adapter, row=None):
    token = uuid4().hex
    if row is None:
        row = {}
    row.update(engine=engine, build=build, case=asdict(case) if case else EXTENSION,
               cleanup={}, states={}, exports={}, result="failed")
    db = None
    if engine != "File":
        row["sql_name"] = "ibcmd_accept_" + token
    try:
        with workspace(args.scratch, token, row["cleanup"], args.peak_gib) as work:
            if case is None:
                native = (case_archive(args.corpus_repo, args.fixtures, build, work / "pinned", case)
                          if args.corpus_repo is not None else
                          pilot.combined(build).parent / "extensions/combined-real-world")
                row["objects"] = extension_inputs(native, build)
            try:
                with open_adapter(engine, args.binary, build, work, token) as db:
                    if case is None:
                        if not hasattr(db, "extension"):
                            raise NotImplementedError("extension unavailable")
                        extension(db, native, work, row)
                    else:
                        native = (case_archive(args.corpus_repo, args.fixtures, build, work / "pinned", case)
                                  if args.corpus_repo is not None else pilot.combined(build) / "native")
                        source, edited, row["uuid"] = prepare(work, case, native)
                        transition(db, work, row, case, source, edited)
            finally:
                if engine != "File" and getattr(db, "removed", None) is False:
                    row["cleanup"]["sql_pending"] = True
        row["result"] = "refused" if row.get("refusal") else "exact"
    except NotImplementedError as exc:
        row.update(result="unchecked", reason=str(exc))
    except Exception as exc:
        row["reason"] = str(exc) if isinstance(exc, (ValueError, FileCommandError)) else type(exc).__name__
    finally:
        if engine != "File":
            row["sql_removed"] = getattr(db, "removed", None)
            row["sql_bytes"] = getattr(db, "size_bytes", None)
    if row["cleanup"].get("status") != "removed" or row.get("sql_removed") is False:
        row["result"] = "failed"
    return row


def check_pilot_edit(row):
    """Cross-check the evidence behind an explicit P0 edit counted as exact."""
    case = pilot.Case(row["operation"], row["field"], row["old"], row["new"],
                      row["server"], row["short"])
    if case.new is None or case.unchanged:
        return
    require(row["requested_file"] == case.path and row["server_input"] == case.server,
            "different pilot input")
    observed = row["observed"]
    require(observed == row["input"] and observed["present"] is True
            and observed["value"] == case.new, "different pilot value or UUID")
    require(row["input_sha256"] and row["output_sha256"] == row["input_sha256"],
            "different pilot tree")
    if case.operation == "saved_cf":
        require(row["prior_sha256"] and row["reverse"]["output_sha256"] == row["prior_sha256"],
                "different pilot reverse tree")


def p0_report(path, binary_sha256, fixtures, repo=None):
    if path is None:
        return dict(passed=False, reason="no pilot evidence")
    payload = path.read_bytes()
    data = json.loads(payload)
    require(data["binary_sha256"] == binary_sha256 and data["fixtures"] == fixtures,
            "different pilot binary or fixtures")
    result = pilot.check_p0(data["profiles"])
    for profile in data["profiles"]:
        build = profile["build"]
        if result["passed"]:
            for row in [*profile["cases"], profile["comment_control"]]:
                check_pilot_edit(row)
        if repo is None:
            manifest = json.loads((pilot.combined(build) / "manifest.json").read_bytes())
        else:
            manifest = json.loads(git(repo, "--no-replace-objects", "show",
                                      f"{fixtures}:coverage/{build}/combined/manifest.json"))
        require(profile["independent"]["saved_cf_sha256"] ==
                manifest["configuration_cf"]["decoded_sha256"], "different P0 saved CF")
    return dict(result, evidence_sha256=sha256(payload).hexdigest(), binary_sha256=data["binary_sha256"],
                fixtures=data["fixtures"], version=data["version"])


def verify_pilot(path, result, version):
    if path is not None:
        require(result["version"] == version and pilot.digest(path) == result["evidence_sha256"],
                "pilot CLI version differs or pilot evidence changed")


def main():
    from db_acceptance_adapters import open_adapter

    matrix = [*cases(), None]
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    parser.add_argument("report", type=Path)
    parser.add_argument("--sha256", required=True)
    parser.add_argument("--revision", required=True, help="full common B6 commit")
    parser.add_argument("--corpus-repo", type=Path, help="local 1c-fixtures repository with the pinned commit")
    parser.add_argument("--scratch", type=Path, required=True)
    parser.add_argument("--peak-gib", type=int, required=True,
                        help="reserved peak per volume including concurrent work")
    parser.add_argument("--p0", type=Path, help="property_pilot.py --require-p0 report")
    parser.add_argument("--engine", choices=ENGINES)
    parser.add_argument("--build", choices=pilot.BUILDS)
    parser.add_argument("--case", type=int, choices=range(len(matrix)))
    args = parser.parse_args()
    args.binary = args.binary.resolve(strict=True)
    args.scratch = args.scratch.resolve(strict=True)
    require(args.scratch.is_dir() and args.peak_gib > 0, "invalid workspace or peak")
    candidate = args.p0 is not None and all(x is None for x in (args.case, args.engine, args.build))
    initial = source_identity(args.revision, args.corpus_repo, candidate)
    require(pilot.digest(args.binary) == args.sha256, "unexpected binary")
    args.fixtures = fixtures = initial["gitlink_head"]
    version = subprocess.check_output([args.binary, "--telemetry", "--version"], text=True).strip()
    require(version.startswith("ibcmd-rs "), "unexpected version")
    pilot_result = p0_report(args.p0, args.sha256, fixtures, args.corpus_repo)
    verify_pilot(args.p0, pilot_result, version)
    report = dict(revision=args.revision, fixtures=fixtures, binary_sha256=args.sha256,
                  source=initial, end_verified=False,
                  version=version, p0=pilot_result, profiles=[], passed=False)
    with args.report.open("x", encoding="utf-8") as output:
        try:
            for build in pilot.BUILDS:
                if args.build and args.build != build:
                    continue
                for engine in ENGINES:
                    if args.engine and args.engine != engine:
                        continue
                    group = dict(build=build, engine=engine, rows=[], counts={})
                    report["profiles"].append(group)
                    counts = Counter()
                    for i, case in enumerate(matrix):
                        if args.case is not None and i != args.case:
                            continue
                        # Keep cleanup evidence in the report even when the operator cancels.
                        row = dict(replay=["--build", build, "--engine", engine, "--case", str(i)])
                        try:
                            measure(engine, build, case, args, open_adapter, row)
                        except KeyboardInterrupt:
                            row.update(result="failed", reason="interrupted")
                            raise
                        finally:
                            if "case" in row:
                                group["rows"].append(row)
                                counts[row["result"]] += 1
                                group["counts"] = dict(counts)
                        require(row["cleanup"].get("status") == "removed" and
                                row.get("sql_removed") is not False,
                                "work cleanup or reserve check failed")
            require(pilot.digest(args.binary) == args.sha256, "binary changed during run")
            require(source_identity(args.revision, args.corpus_repo, candidate) == initial,
                    "source identity changed during run")
            verify_pilot(args.p0, pilot_result, version)
            report["end_verified"] = True
            report["passed"] = (candidate and pilot_result["passed"] and len(report["profiles"]) == 9
                                and all(len(p["rows"]) == len(matrix) and
                                        set(p["counts"]) <= {"exact", "refused"}
                                        for p in report["profiles"]))
        finally:
            json.dump(report, output, indent=2)
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
