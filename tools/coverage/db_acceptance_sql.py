"""Disposable SQL adapters for the public database acceptance cases.

Opt in on a dedicated local test server with IBCMD_ACCEPT_MSSQL_PORT
(sqlcmd, integrated authentication) or IBCMD_ACCEPT_PG_PORT (psql,
IBCMD_ACCEPT_PG_USER and IBCMD_ACCEPT_PG_PASSWORD). No existing database
name is accepted. The driver supplies a verified executable and owns work.
"""
from contextlib import contextmanager
from hashlib import sha256
import json
import os
import re
import shutil
import stat
import subprocess
from uuid import UUID, uuid4
from xml.etree import ElementTree

from db_acceptance_adapters import catalog_refusal


class SqlOperationError(ValueError):
    """Only fixed diagnostics may reach the report. Never include output, arguments or SQL."""


def require(condition, message):
    if not condition:
        raise SqlOperationError(message)


def digest(values):
    return sha256(json.dumps(values, sort_keys=True).encode()).hexdigest()


def check_archive_export(result):
    # Ordinary database CF service rows have no XML counterpart. Reject all
    # other opaque or failed records, even when cf export exits successfully.
    try:
        report = json.loads(result.stderr if result.returncode else result.stdout)
    except (TypeError, ValueError):
        raise SqlOperationError("active archive export: unreadable report") from None
    require(isinstance(report, dict) and report.get("command") == "export",
            "active archive export: wrong report")
    if result.returncode or report.get("ok") is not True:
        known = ("open_failed", "invalid_archive", "export_failed", "missing_root_descriptor",
                 "opaque_export_refused", "entry_export_failed", "invalid_profile")
        for error in report.get("errors", []):
            if isinstance(error, dict) and error.get("code") in known:
                raise SqlOperationError("active archive export: " + error["code"])
        raise SqlOperationError("active archive export failed")
    storage = report.get("export", {}).get("storage", {})
    entries = storage.get("entries")
    require(entries and storage.get("failed") == 0, "active archive export: failed or missing entries")
    opaque = [entry["logical_name"] for entry in entries if entry["disposition"] == "opaque"]
    supported = sum(entry["disposition"] == "supported" for entry in entries)
    require(len(opaque) == storage.get("opaque") and supported == storage.get("supported")
            and supported + len(opaque) == len(entries) and supported > 0,
            "active archive export: inconsistent entry counts")
    require(len(opaque) == len(set(opaque)) and set(opaque) <= {"root", "version", "versions"},
            "active archive export: unexpected opaque entry")


def refusal(report, expected_field=None):
    error = str(report.get("error", ""))
    if ("selected files have no changes" in error
            or "the tree has no changes against the base" in error):
        return "no_changes"
    # Match the field at the diagnostic itself. A path or an earlier
    # message can also contain the requested field name.
    if (expected_field == "ClientOrdinaryApplication"
            and report.get("operation") == "infobase config import files"
            and error.rsplit(": ", 1)[-1]
            == 'CommonModule missing property FieldId("CommonModule.ClientOrdinaryApplication")'):
        return "invalid_input"
    if expected_field in ("CheckUnique", "Autonumbering", "LevelCount", "CodeLength",
                          "ClientOrdinaryApplication"):
        field = re.escape(expected_field)
        if re.search(rf"missing required (?:property|field) [<`]{field}[>`]"
                     rf"|\b{field}\b: (?:missing required field$|invalid (?:boolean|integer) value"
                     r"|cannot parse integer from empty string)", error):
            return "invalid_input"
    # Full import errors can include paths, database names and XML differences.
    # Keep the refusal unchecked and expose only the operation that failed.
    if report.get("operation") == "infobase config import":
        patch = "не удалось загрузить дерево поверх конфигурации файловой базы:"
        # Only the exact public pilot path is safe to include. Other diagnostics
        # may name private files. A failed round trip is never a verified refusal.
        if error == (patch + " the loaded file does not export back to the edited tree -- "
                     "the compiler does not write these faithfully yet, so nothing was written: "
                     "Catalogs/CovTemplate.xml"):
            raise NotImplementedError("SQL import: tree patch: round-trip mismatch in Catalogs/CovTemplate.xml")
        for prefix, step in (
            ("failed to read the config table:", "config read"),
            ("не удалось собрать .cf из CONFIG файловой базы:", "config archive"),
            (patch, "tree patch"),
            ("Не удалось проверить результат загрузки:", "verification failed"),
            ("Загрузка отменена: конфигурация базы после неё не совпала бы с деревом ",
             "verification mismatch"),
            ("не удалось записать configsave базы ", "configsave write"),
        ):
            if error.startswith(prefix):
                raise NotImplementedError("SQL import: " + step)
    raise NotImplementedError("unclassified SQL import refusal")


@contextmanager
def open_adapter(engine, binary, build, work, marker):
    db = SqlAdapter(engine, binary, build, work, marker)
    try:
        yield db
    finally:
        if db.removed is False and db.identity is not None:
            db.remove()


class SqlAdapter:
    def __init__(self, engine, binary, build, work, marker):
        require(engine in ("MSSQL", "PostgreSQL"), "unknown SQL engine")
        require(build in ("8.3.27.2214", "8.5.1.1150", "8.5.1.1529"), "unknown SQL profile")
        require(re.fullmatch("[0-9a-f]{32}", marker) and UUID(marker).version == 4, "bad marker")
        require(binary.is_absolute() and binary.is_file() and binary.resolve() == binary,
                "expected a verified absolute executable")
        require(work.is_absolute() and work.is_dir() and work.resolve() == work
                and work.name == "db-acceptance-" + marker, "unsafe workspace")
        self.binary, self.build, self.work, self.marker = binary, build, work, marker
        self.workspace = work.stat()
        self.pg = engine == "PostgreSQL"
        self.backend = "postgres" if self.pg else "mssql"
        self.name = "ibcmd_accept_" + marker
        self.removed = self.size_bytes = None
        self.admin = "postgres" if self.pg else "master"
        self.identity = self.baseline_row = self.catalog = None
        self.env = {k: v for k, v in os.environ.items()
                    if not k.upper().startswith(("IBCMD", "PG", "SQLCMD"))}
        self.env.update(TEMP=str(work), TMP=str(work), TMPDIR=str(work))
        tool = "psql" if self.pg else "sqlcmd"
        self.client = shutil.which(tool)
        key = "IBCMD_ACCEPT_PG_PORT" if self.pg else "IBCMD_ACCEPT_MSSQL_PORT"
        port = os.environ.get(key, "")
        if not port or not self.client:
            raise NotImplementedError(f"requires {tool} and a disposable server on {key}")
        require(re.fullmatch("[0-9]{1,5}", port) and 0 < int(port) <= 65535, "invalid lab port")
        host = "127.0.0.1"
        server = host + (":" if self.pg else ",") + port
        self.target = ["--dbms=" + ("PostgreSQL" if self.pg else "MSSQLServer"),
                       "--db-server=" + server, "--db-name=" + self.name,
                       "--platform=" + build, "--data=" + str(work / "data")]
        if self.pg:
            user = os.environ.get("IBCMD_ACCEPT_PG_USER")
            password = os.environ.get("IBCMD_ACCEPT_PG_PASSWORD")
            if not user or not password:
                raise NotImplementedError("requires credentials for disposable PostgreSQL")
            self.env["PGPASSWORD"] = password
            self.target += ["--db-user=" + user, "--db-pwd-env=PGPASSWORD"]
            self.client_args = ["-X", "-w", "-qAt", "-v", "ON_ERROR_STOP=1",
                                "-h", host, "-p", port, "-U", user]
        else:
            self.client_args = ["-E", "-C", "-b", "-x", "-l", "8", "-t", "45", "-W",
                                "-h", "-1", "-s", "|", "-w", "2048", "-S", "tcp:" + server]
            self.env["IBCMD_RS_DB_TRUST_CERT"] = "true"

    def sql(self, query, admin=False, *, failure="SQL client command failed"):
        database = self.admin if admin else self.name
        args = [self.client, *self.client_args, "-d", database]
        if self.pg:
            args += ["-c", query]
        else:
            args += ["-Q", "SET NOCOUNT ON; " + query]
        result = subprocess.run(args, cwd=self.work, env=self.env, capture_output=True,
                                stdin=subprocess.DEVNULL, timeout=60)
        require(not result.returncode, failure)
        try:
            return result.stdout.decode("ascii").strip()
        except UnicodeDecodeError:
            raise SqlOperationError("non-ASCII SQL client result") from None

    def mssql_files(self, *, present):
        # The enclosing workspace is unique to this case. Never inherit the
        # instance's data/log directories or follow a replaced work directory.
        require(self.work.drive.upper() == "F:" and self.name == "ibcmd_accept_" + self.marker
                and self.work.name == "db-acceptance-" + self.marker
                and self.work.resolve(strict=True) == self.work
                and os.path.samestat(self.workspace, self.work.lstat()), "unsafe MSSQL workspace on F:")
        files = tuple(self.work / (self.name + ext) for ext in (".mdf", ".ldf"))
        for path in files:
            try:
                info = path.lstat()
            except FileNotFoundError:
                require(not present, "missing SQL file")
                continue
            require(present, "unexpected SQL file")
            require(stat.S_ISREG(info.st_mode) and info.st_nlink == 1
                    and not info.st_file_attributes & stat.FILE_ATTRIBUTE_REPARSE_POINT,
                    "unsafe SQL file")
        return files

    def owner(self):
        require(re.fullmatch("ibcmd_accept_[a-f0-9]{32}", self.name), "bad scratch database name")
        if self.pg:
            query = (f"SELECT oid FROM pg_database WHERE datname='{self.name}' "
                     "AND pg_get_userbyid(datdba)=current_user")
        else:
            # Hex avoids sqlcmd's output code page and collation-dependent path comparisons.
            files = self.mssql_files(present=True)
            query = ("SELECT CONCAT(CONVERT(varchar(36),r.database_guid),'|',f.type,'|',"
                     "CONVERT(varchar(1040),CONVERT(varbinary(520),f.physical_name),2)) "
                     "FROM sys.databases d "
                     "JOIN sys.database_recovery_status r ON d.database_id=r.database_id "
                     "JOIN sys.master_files f ON f.database_id=d.database_id "
                     f"WHERE d.name=N'{self.name}' AND d.owner_sid=SUSER_SID() ORDER BY f.type")
        value = self.sql(query, admin=True, failure="SQL ownership query failed")
        if not self.pg:
            guid = value.partition("|")[0]
            expected = [f"{guid}|{kind}|{str(path).encode('utf-16le').hex().upper()}"
                        for kind, path in enumerate(files)]
            require(value.splitlines() == expected, "unexpected SQL file binding or owner")
            value = guid
        require(value and (value.isdecimal() and int(value) > 0 if self.pg else UUID(value).int),
                "missing SQL ownership")
        return self.name, value

    def guard(self):
        require(self.identity and self.owner() == self.identity, "SQL identity changed")

    def allocate(self):
        require(self.identity is None and self.removed is None, "already allocated")
        # Never arm DROP on a failed CREATE, including an unexpected name collision.
        if self.pg:
            query = f"CREATE DATABASE {self.name} ENCODING 'UTF8' TEMPLATE template0"
        else:
            # sqlcmd -x disables $() substitution. Quote Unicode SQL literals independently.
            data, log = (str(path).replace("'", "''") for path in self.mssql_files(present=False))
            query = (f"CREATE DATABASE [{self.name}] ON PRIMARY "
                     f"(NAME=N'{self.name}', FILENAME=N'{data}') LOG ON "
                     f"(NAME=N'{self.name}_log', FILENAME=N'{log}') COLLATE Cyrillic_General_CI_AS")
        try:
            self.sql("SELECT 1", admin=True)
        except (SqlOperationError, OSError) as exc:
            raise NotImplementedError("disposable SQL server unavailable") from exc
        # A timeout can follow a committed CREATE. Block further cases on
        # any uncertain outcome, but authorize DROP only after both checks.
        self.removed = False
        self.sql(query, admin=True, failure="SQL database allocation failed")
        self.identity = self.owner()

    def remove(self):
        require(self.removed is False, "no pending SQL cleanup")
        self.guard()
        if self.pg:
            size = f"SELECT pg_database_size('{self.name}')"
            busy = f"SELECT count(*) FROM pg_stat_activity WHERE datname='{self.name}'"
            exists = f"SELECT count(*) FROM pg_database WHERE datname='{self.name}'"
        else:
            size = ("SELECT SUM(CAST(size AS bigint))*8192 FROM sys.master_files "
                    f"WHERE database_id=DB_ID('{self.name}')")
            busy = f"SELECT count(*) FROM sys.dm_exec_sessions WHERE database_id=DB_ID('{self.name}')"
            exists = f"SELECT count(*) FROM sys.databases WHERE name=N'{self.name}'"
        try:
            self.size_bytes = int(self.sql(size, admin=True))
        except (ValueError, RuntimeError, OSError, subprocess.TimeoutExpired):
            self.size_bytes = None
        require(self.sql(busy, admin=True, failure="SQL session query failed") == "0", "active SQL sessions")
        self.guard()
        self.sql("DROP DATABASE " + self.name, admin=True, failure="SQL drop failed")
        require(self.sql(exists, admin=True, failure="SQL absence check failed") == "0", "SQL database retained")
        if not self.pg:
            self.mssql_files(present=False)
        self.identity = None
        self.removed = True

    def run(self, *args, allow_refusal=False, expected_field=None):
        self.guard()
        require(self.work.resolve() == self.work and os.path.samestat(self.workspace, self.work.stat()),
                "workspace changed")
        cmd = [str(self.binary), "--telemetry", *map(str, args)]
        report = self.work / (uuid4().hex + ".json")
        require(not os.path.lexists(report), "stale SQL receipt")
        if args[0] == "infobase":
            cmd += [*self.target, "--report=" + str(report)]
        result = subprocess.run(cmd, cwd=self.work, env=self.env, stdin=subprocess.DEVNULL,
                                capture_output=True, timeout=300)
        if args[0] == "cf":
            check_archive_export(result)
            return
        require(report.is_file() and not report.is_symlink(), "missing SQL receipt")
        data = json.loads(report.read_text(encoding="utf-8-sig"))
        if result.returncode or data.get("ok") is False:
            if (allow_refusal and result.returncode and data.get("ok") is False
                    and data.get("operation") in ("infobase config import", "infobase config import files")):
                if (self.pg and expected_field and args[:3] == ("infobase", "config", "import")
                        and len(args) == 4 and data["operation"] == "infobase config import"
                        and catalog_refusal(args[3], expected_field, data.get("error"))):
                    return "invalid_input"
                return refusal(data, expected_field)
            if (data.get("operation") == "infobase config apply" and data.get("ok") is False
                    and any(reason in str(data.get("error")) for reason in (
                        "metadata descriptor changes require a typed service transition",
                        "existing File structural route requires a declared retained Catalog"))):
                raise NotImplementedError("SQL apply does not support this transition")
            if args[:2] == ("infobase", "create"):
                if "create" in data and "apply" in data:
                    raise SqlOperationError("initial SQL apply failed after creation")
                raise SqlOperationError("SQL infobase creation or initial import failed")
            failures = {"import": "SQL import failed", "apply": "SQL apply failed",
                        "save": "active SQL save failed", "export": "staged SQL export failed"}
            raise SqlOperationError(failures.get(args[2], "SQL operation failed"))
        if "backend" in data:
            require(data["db_name"] == self.name and data["backend"].startswith(self.backend + "-"),
                    "wrong SQL target")
        return data

    def tables(self):
        query = ("SELECT tablename FROM pg_tables WHERE schemaname='public'" if self.pg else
                 "SELECT name FROM sys.tables WHERE schema_id=SCHEMA_ID(N'dbo')")
        names = self.sql(query, failure="SQL table inventory failed").splitlines()
        require(all(re.fullmatch("[a-zA-Z_][a-zA-Z_0-9]*", t) for t in names), "unexpected SQL name")
        return names

    def check_input(self, source):
        require(source.parent == self.work and source.is_dir() and source.resolve() == source
                and (source / "Configuration.xml").is_file(), "expected a synthetic case directory")

    def reference_table(self, catalog_uuid):
        helper = os.environ.get("IBCMD_FILE_SNAPSHOT")
        if not helper or not os.path.isabs(helper) or not os.path.isfile(helper):
            raise NotImplementedError("set IBCMD_FILE_SNAPSHOT to the built acceptance_snapshot example")
        require(str(UUID(catalog_uuid)) == catalog_uuid, "expected a catalog UUID")
        # Only the single-part bootstrap representation is supported. Do not
        # filter by PartNo: a second part must invalidate the whole witness.
        if self.pg:
            query = ("SELECT partno,datasize,encode(binarydata,'hex') FROM public.params "
                     "WHERE lower(filename::text)='dbnames'")
        else:
            # Keep every hex line below sqlcmd's width and avoid varchar(max)
            # output truncation. Read the row only once.
            query = ("DECLARE @part int,@size bigint,@data varbinary(max),@pos int=1; "
                     "SELECT @part=PartNo,@size=DataSize,@data=BinaryData "
                     "FROM dbo.Params WHERE FileName=N'DBNames'; "
                     "IF @@ROWCOUNT=1 BEGIN SELECT CONCAT(@part,'|',@size,'|'); "
                     "WHILE @pos<=DATALENGTH(@data) BEGIN "
                     "SELECT CONVERT(varchar(1024),SUBSTRING(@data,@pos,512),2); "
                     "SET @pos+=512; END END")
        value = self.sql(query, failure="SQL DBNames read failed")
        if not self.pg:
            value = "".join(value.splitlines())
        row = re.fullmatch(r"0\|([1-9][0-9]{0,7})\|([0-9a-fA-F]+)", value)
        require(row and len(row[2]) == 2 * int(row[1]), "expected one complete bootstrap DBNames row")
        result = subprocess.run([helper, "reference", catalog_uuid], input=bytes.fromhex(row[2]),
                                cwd=self.work, env={k: v for k, v in self.env.items() if k != "PGPASSWORD"},
                                capture_output=True, timeout=60)
        require(not result.returncode and re.fullmatch(rb"[1-9][0-9]{0,18}\r?\n", result.stdout),
                "SQL catalog reference lookup failed")
        return "_reference" + result.stdout.decode("ascii").strip()

    def create(self, source, *, catalog_uuid=None):
        self.check_input(source)
        self.allocate()
        self.guard()
        require(not self.tables(), "non-empty database")
        args = [] if self.pg else ["--force"]
        report = self.run("infobase", "create", "--locale=ru_RU", "--import=" + str(source),
                          "--apply", *args)
        made, applied = report["create"], report["apply"]
        require(made["db_name"] == self.name and made["database_created"] is False
                and made["backend"] == self.backend + "-infobase-create"
                and applied["executed"] is True and applied["nothing_to_apply"] is False
                and UUID(applied["generation" if self.pg else "new_generation"]).int,
                "did not apply the initial database")
        self.guard()
        candidates = [t for t in self.tables() if re.fullmatch("_reference[0-9]+", t, re.I)]
        if catalog_uuid is not None:
            target = self.reference_table(catalog_uuid)
            candidates = [t for t in candidates if t.lower() == target]
            self.guard()
        if len(candidates) != 1:
            raise NotImplementedError("expected one unrelated catalog for the synthetic marker")
        self.catalog = candidates[0]
        table = self.qualified(self.catalog)
        schema = "public" if self.pg else "dbo"
        columns = self.sql("SELECT lower(column_name) FROM information_schema.columns "
                           f"WHERE table_schema='{schema}' AND table_name='{self.catalog}'",
                           failure="catalog column inventory failed")
        fields = set(columns.splitlines())
        required = {"_idrref", "_version", "_marked", "_predefinedid", "_description"}
        if fields not in (required, required | {"_code"}):
            raise NotImplementedError("unexpected synthetic catalog structure")
        key = self.marker
        if self.pg:
            values = f"decode('{key}','hex'),17,false,decode(repeat('00',16),'hex')"
            columns = "_idrref,_version,_marked,_predefinedid"
        else:
            values = f"0x{key},0x00,0x{'00' * 16}"
            columns = "_IDRRef,_Marked,_PredefinedID"
        if "_code" in fields:
            columns += ",_Code"
            values += ",'1'"
        require(self.sql(f"SELECT count(*) FROM {table}", failure="catalog count failed") == "0",
                "catalog not empty")
        self.sql(f"INSERT INTO {table} ({columns},_Description) "
                 f"SELECT {values},'P0-{key[:12]}' WHERE NOT EXISTS (SELECT 1 FROM {table})",
                 failure="control record insert failed")
        self.baseline_row = self.snapshot()["catalog_row"]

    def qualified(self, table):
        return f'public."{table}"' if self.pg else f"dbo.[{table}]"

    def read_marker(self):
        # Read the entire control table. Binary output avoids case-insensitive
        # comparisons and preserves trailing spaces even with sqlcmd -W.
        table = self.qualified(self.catalog)
        if self.pg:
            query = ("SELECT encode(_idrref,'hex'),encode(convert_to(_description::text,'UTF8'),'hex') "
                     f"FROM {table}")
        else:
            query = ("SELECT CONVERT(varchar(max),_IDRRef,2),"
                     f"CONVERT(varchar(max),CONVERT(varbinary(max),_Description),2) FROM {table}")
        description = "P0-" + self.marker[:12]
        encoded = description.encode("utf-8" if self.pg else "utf-16le").hex()
        actual = self.sql(query, failure="control record read failed")
        require(actual.lower() == f"{self.marker}|{encoded}", "missing or altered control record")
        return digest([self.marker, description])

    def snapshot(self):
        self.guard()
        names = self.tables()
        require(self.catalog in names, "missing catalog")
        marker = self.read_marker()
        # Each row contributes one digest, including duplicate rows and all blob parts.
        value = ("encode(sha256(convert_to(to_jsonb(t)::text,'UTF8')),'hex')" if self.pg else
                 "CONVERT(varchar(64),HASHBYTES('SHA2_256',"
                 "(SELECT t.* FOR JSON PATH,INCLUDE_NULL_VALUES,WITHOUT_ARRAY_WRAPPER)),2)")
        rows = {name.lower(): [] for name in names}
        require(len(rows) == len(names), "ambiguous table names")
        # Batch tables to keep Windows argument lengths bounded.
        for offset in range(0, len(names), 48):
            batch = " UNION ALL ".join(
                f"SELECT '{name.lower()}',{value} FROM {self.qualified(name)} t"
                for name in names[offset:offset + 48])
            for line in self.sql(batch, failure="SQL row fingerprint query failed").splitlines():
                name, _, row = line.partition("|")
                require(name in rows and re.fullmatch("[a-fA-F0-9]{64}", row), "bad row fingerprint")
                rows[name].append(row)
        require(len(rows[self.catalog.lower()]) == 1, "unexpected catalog rows")
        require(rows.get("config") and "configsave" in rows, "missing configuration tables")
        hashes = {name: digest(sorted(values)) for name, values in rows.items()}
        # No measured rebuild authorizes ignoring _Code or _Version changes.
        catalog_row = hashes[self.catalog.lower()]
        require(self.baseline_row in (None, catalog_row), "full control record changed")
        return dict(marker=marker, catalog_row=catalog_row, database=digest(self.identity),
                    active=hashes["config"], staged=hashes["configsave"], tables=digest(hashes))

    def stage(self, source, partial=None, *, expected_field=None):
        self.check_input(source)
        if partial is not None:
            require(re.fullmatch(r"[A-Za-z0-9_]+/[A-Za-z0-9_]+\.xml", partial),
                    "invalid partial descriptor path")
            args = ["files", "--base-dir=" + str(source), "--partial", partial]
        else:
            args = [source]
        with self.check_refusal():
            report = self.run("infobase", "config", "import", *args, allow_refusal=True,
                              expected_field=expected_field)
        if isinstance(report, str):
            return report
        require(report["backend"] in (self.backend + "-configsave-stage",
                                      self.backend + "-configsave-files-stage"), "wrong stage")
        if partial is not None:
            require(report["stage_mode"] == "patch" and report["files"] == [partial],
                    "wrong staging selection")
            if report["staged_rows_after"]:
                descriptor = ElementTree.parse(source / partial).getroot()[0]
                expected = str(UUID(descriptor.attrib["uuid"]))
                self.guard()
                pending = self.sql("SELECT lower(filename::text) FROM public.configsave" if self.pg
                                   else "SELECT lower(FileName) FROM dbo.ConfigSave",
                                   failure="pending UUID query failed")
                require(expected in pending.splitlines(), "missing staged object UUID")

    @contextmanager
    def check_refusal(self):
        # The driver checks expected refusals. An exception must not skip
        # the snapshot check on unsupported operations or interrupted writes.
        before = self.snapshot()
        try:
            yield
        except Exception:
            require(self.snapshot() == before, "failed SQL operation changed the database")
            raise

    def apply(self):
        with self.check_refusal():
            report = self.run("infobase", "config", "apply", "--dynamic=disable")
        require(report["operation"] == "infobase config apply" and report["ok"] is True
                and (report.get("nothing_to_apply") is True or report["apply"]["executed"] is True),
                "no committed SQL apply")

    def export(self, destination, staged=False):
        require(destination.parent == self.work and not os.path.lexists(destination), "stale destination")
        before = self.snapshot()
        if staged:
            report = self.run("infobase", "config", "export", destination)
            require(report["backend"] == self.backend + "-config-direct", "wrong staged export")
        else:
            archive = self.work / (uuid4().hex + ".cf")
            report = self.run("infobase", "config", "save", "--db", archive)
            saved = report["save"]
            require(report["backend"] == self.backend + "-config-rows"
                    and saved["configuration"] == "database" and saved["source"] == ("postgres-infobase" if self.pg else "Config")
                    and saved["elements"] > 0 and not saved["staged_elements"], "wrong active save")
            self.run("cf", "export", archive, destination, "--platform", self.build)
        require(self.snapshot() == before, "read changed SQL state")
