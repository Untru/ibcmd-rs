"""Disposable File adapter for the public property pilot. Never accepts a database path."""
from contextlib import contextmanager
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import subprocess
from uuid import uuid4
from xml.etree import ElementTree

import property_pilot as pilot


def file_hash(path):
    h = sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def missing_check_unique(source, errors):
    # The self-check also rejects present values on older builds. Only the
    # requested omission and the single corresponding path are evidence.
    if errors != [
        "[ERROR] не удалось загрузить дерево поверх конфигурации файловой базы: "
        "the loaded file does not export back to the edited tree -- "
        f"the compiler does not write these faithfully yet, so nothing was written: {pilot.CATALOG}",
        "[ERROR] Импорт конфигурации из XML завершен с ошибкой",
    ]:
        return False
    root = ElementTree.fromstring((source / pilot.CATALOG).read_bytes())
    catalog, = root
    properties, = catalog.findall("{*}Properties")
    return (catalog.tag.rsplit("}", 1)[-1] == "Catalog"
            and properties.findtext("{*}Name") == Path(pilot.CATALOG).stem
            and properties.find("{*}CheckUnique") is None)


class FileCommandError(RuntimeError):
    """First File diagnostic on synthetic input, with the scratch path removed."""


class FileAdapter:
    def __init__(self, binary, build, work, marker, helper):
        self.binary = binary.resolve(strict=True)
        self.helper = helper.resolve(strict=True)
        self.work = work.resolve(strict=True)
        self.marker = marker
        self.db = self.work / ("file-" + marker)
        self.platform = "--platform=" + build
        self.target = ("--db-path=" + str(self.db), self.platform)
        self.generation = None

    def _command(self, *args, report=False, measure=False, expected_field=None):
        cmd = [self.binary, "--telemetry", *args]
        if report:
            receipt = self.work / (uuid4().hex + ".json")
            cmd.append("--report=" + str(receipt))
        result = subprocess.run(cmd, cwd=self.work, capture_output=True, timeout=300,
                                stdin=subprocess.DEVNULL)
        if result.returncode:
            diagnostic = result.stderr.decode("utf-8", "replace")
            errors = [line for line in diagnostic.splitlines() if line.startswith("[ERROR]")]
            if measure and errors:
                error = errors[0]
                if "selected Catalog descriptor compilation is not yet supported" in error:
                    raise NotImplementedError("File selected Catalog import")
                # The CLI appends a localized summary after the specific diagnostic.
                if expected_field == "CheckUnique":
                    if (args[:3] == ("infobase", "config", "import") and args[3] != "files"
                            and missing_check_unique(args[-1], errors)):
                        return "invalid_input"
                elif expected_field and re.search(
                        rf'missing property FieldId\("(?:CommonModule|Catalog)\.{re.escape(expected_field)}"\)',
                        error):
                    return "invalid_input"
            detail = errors[0] if errors else "no diagnostic"
            for root in (str(self.work), self.work.as_posix()):
                detail = detail.replace(root, "<work>")
            raise FileCommandError(f"File {' '.join(args[:3])} ({result.returncode}) {detail[:360]}")
        if report:
            return json.loads(receipt.read_bytes())
        return None

    def _inspect(self, action, source=subprocess.DEVNULL):
        result = subprocess.run([self.helper, action, self.marker], cwd=self.work, stdin=source,
                                capture_output=True, timeout=120)
        if result.returncode:
            raise RuntimeError(f"File marker/index check failed: {result.stderr[:240]!r}")
        marker, active, staged = result.stdout.decode("ascii").split()
        if marker != self.marker or not all(re.fullmatch("[0-9a-f]{64}", h) for h in (active, staged)):
            raise RuntimeError("invalid File witness")
        return dict(marker=marker, active=active, staged=staged)

    def create(self, source):
        seed = self.work / ("seed-" + self.marker)
        if seed.exists() or self.db.exists():
            raise FileExistsError("File workspace already in use")
        response = self._command("infobase", "create", "--db-path=" + str(seed), self.platform,
                                 "--locale=ru_RU", "--apply", "--import=" + str(source), report=True)
        applied = response["apply"]
        if not applied["ok"] or applied["nothing_to_apply"] or not applied["generation"]:
            raise RuntimeError("first publication missing")
        self.generation = applied["generation"]
        # Only a fresh copy receives the indexed control row. The original stays read-only.
        with (seed / "1Cv8.1CD").open("rb") as stream:
            state = self._inspect("seed", stream)
        if state["staged"] != sha256().hexdigest() or state["active"] == sha256().hexdigest():
            raise RuntimeError("unexpected initial File tables")

    def stage(self, source, partial=None, *, expected_field=None):
        args = (*self.target, source)
        if partial is not None:
            args = ("files", *self.target, "--base-dir=" + str(source), "--partial", partial)
        return self._command("infobase", "config", "import", *args,
                             measure=True, expected_field=expected_field)

    def apply(self):
        response = self._command("infobase", "config", "apply", *self.target,
                                 "--dynamic=disable", report=True)
        if not response["ok"] or response["backend"] != "file-infobase-own-apply":
            raise RuntimeError("missing File apply receipt")
        generation = response["generation"]
        if not generation or response["nothing_to_apply"] != (generation == self.generation):
            raise RuntimeError("File apply generation disagrees with receipt")
        self.generation = generation

    def export(self, destination, staged=False):
        if destination.exists():
            raise FileExistsError(destination)
        if staged:
            self._command("infobase", "config", "export", *self.target, destination)
        else:
            cf = self.work / (uuid4().hex + ".cf")
            self._command("infobase", "config", "save", *self.target, "--db", cf)
            self._command("cf", "export", cf, destination, self.platform)

    def snapshot(self):
        state = self._inspect("read")
        backup = self.db / "1Cv8.1CD.ibcmd-rs.bak"
        return dict(state, database=file_hash(self.db / "1Cv8.1CD"),
                    backup=file_hash(backup) if backup.exists() else None,
                    generation=self.generation)


@contextmanager
def open_adapter(engine, binary, build, work, marker):
    """The caller owns one new work directory and removes it after all handles close."""
    if not re.fullmatch("[0-9a-f]{32}", marker):
        raise ValueError("expected private UUID token")
    if engine == "File":
        probe = os.environ.get("IBCMD_FILE_SNAPSHOT")
        if not probe or not Path(probe).is_absolute() or not Path(probe).is_file():
            raise NotImplementedError("set IBCMD_FILE_SNAPSHOT to the built acceptance_snapshot example")
        yield FileAdapter(binary, build, work, marker, Path(probe))
    elif engine in ("MSSQL", "PostgreSQL"):
        from db_acceptance_sql import open_adapter as sql
        with sql(engine, binary, build, work, marker) as db:
            yield db
    else:
        raise ValueError("unknown engine")
